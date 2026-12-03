# Trace audit, 29 Nov 2026

Independent audit: is what the user said recorded and delivered as he meant it? Done from his own typed messages, not from Strategy's summaries. Read-only; nothing committed, no code or register edited, no laptop or exe touched, no music file touched.

## Headline

- **Source:** 2,181 typed messages (21 Oct to 29 Nov) from the 8 Harvesta, MWBlite and Craft Anything project folders (compaction summaries, tool output, cross-session relays and auto-generated check prompts removed). Extracted to **895 distinct asks, decisions and rules** (Sonnet agents, duplicates merged).
- **Asks to records:** 787 of 895 (88%) have a matching record: 456 where his own words are quoted in ROADMAP, BACKLOG, IDEAS, handoffs or memory, and 331 where a row says the same thing in other words. 106 are not confirmed by automated keyword matching (95 weak, 11 none); 2 are trivial. I hand-checked about 35 of the 106: most do have rows, and the real gaps are in the list below. The rest need a human or a second pass.
- **Reverse check (rows quoting him):** 758 "the user, verbatim: ..." quotes in ROADMAP, BACKLOG, BACKLOG-v2/v3 and IDEAS. **698 (92%) are found word for word in his typed messages.** 42 more appear only in relayed messages (his sitting notes passed on by Packaging or Strategy; his original is not in any typed chat I could read). **18 are found nowhere**; several are Strategy's own wording or Claude's questions caught inside quote marks.
- **Delivery sample:** 14 "released/closed/built/accepted" BACKLOG rows checked against git: the cited commits exist, with 1 hash that is an exe sha, not a commit, and 1 commit on no branch. 6 features checked in the code at tag v1.1.1 (92454913): 5 present as the row says, 1 incomplete (HV-187).
- **Status counts, BACKLOG.md (299 HV rows):** released 133, accepted 46, built 52, closed 12, other (new, proposed, approved) 56.
- **Most important finding:** the rename "Harvesta PRO" to "Harvesta" (his word: "2. drop") is recorded as RELEASED IN 1.1.0, but the shipped 1.1.1 code still says "Harvesta PRO" in several places the row names.

Status key: DELIVERED, PLANNED, NO ROW, ROW DIFFERS, DROPPED, CONTRADICTED. No DROPPED rows were seen in the samples; I did not read every closed row.

## Gaps (read these first)

### 1. CONTRADICTED, done claim not fully true: "Harvesta PRO" rename (HV-187)
- **His words (18 Nov, ROADMAP row "Seven answers"):** "2. drop." The row says: "PRO is dropped: the product is Harvesta; the rename lands in 1.1".
- **Row HV-187** lists what must change: "the crash report header, the exported-collection footer, the recording artist text, the DJ power mode texts", exe and Setup names harvesta.exe, the health log and the User-Agent. Status: RELEASED IN 1.1.0.
- **Evidence at tag v1.1.1 (92454913), `git grep 'Harvesta PRO'`:** app/src/crash.rs:45 ("Harvesta PRO crash report"); app/src/djmode.rs:571 (restore-file header "Harvesta PRO DJ power mode"); app/src/collection.rs:1330 and :1398 (exported XML product and program name; may be deliberate for import compatibility, the row does not say so); app/src/health.rs:332 (health log start line); app/src/install.rs:456 PRODUCT_NAME = "Harvesta PRO" (a test at :2311 asserts it); app/build.rs:66 exe ProductName and FileDescription "Harvesta PRO"; tools/release.ps1:170-175 and Cargo.toml `name = "harvesta_pro"` (the exe is still harvesta_pro.exe; row item 2 says harvesta.exe, with an exception for what install.rs relies on). 77 occurrences in app/src in total; many are old-install detection and tests.
- **Verdict:** 1.1.1 text the user or a file reader can see still goes against "drop", and the row's RELEASED status is not accurate for these items.

### 2. NO ROW / ROW DIFFERS: "a black cmd window constantly appears" (16 Nov)
- **His words** (session a2c5a833, 16 Nov 08:55): "also, on all the laptops. a black 'cmd' window constantly appears and wont close down."
- **Records:** no row found for this report. The nearest, BACKLOG HV-247 (1.1.1 verification: update-check console flash), calls itself "A verification row, not a reported symptom", which is not how he reported it (all laptops, constant, won't close).

### 3. NO ROW: channel-fader level LEDs stay full when the fader is down (28 Nov)
- **His words** (session aa7fc9a1, 28 Nov 02:25): "When I bring the channel fader down, I'm still showing the LEDs lighting all the way to the top. They don't trim down with the fader."
- **Records:** keyword search of BACKLOG, ROADMAP and IDEAS finds no row. The related 28 Nov mixer decision (1.1.2 mixer to Traktor layout, pre- or post-fader meter option) is a layout row and may be where Strategy meant it to land, but it does not say this is a bug report. Needs a yes or no from V1+ REQ.

### 4. Dynamic grid and the master (HV-123): RESOLVED on re-check
- His words (16 Nov): "Drifting track follows the master. The master does not follow the drifting track." The plan file specs/dynamic-grid-1.2.md (line 54) records exactly this as "decided by the user, 16 Nov", with the Master Clock behaviour when it is the only deck. The row HV-123 links the plan. Not a gap. (Only his "don't show a sliding tempo mid-mix" phrasing is not verbatim in the spec; the behaviour is covered.)

### 5. Records lag the shipped code (1.1.1)
- Published 29 Nov (tag v1.1.1 on 92454913; main 46806da1 "CHANGELOG: v1.1.1 released"). BACKLOG still says "APPROVED for 1.1.1 ... not built" for HV-257 to HV-269, HV-274 to HV-276, HV-278 and HV-279, and "built and merged ... (not published)" for HV-277, while git shows them built and in the published tag. This should resolve when V1+ REQ updates; flagged because the register is the thing being audited.
- The published notes carry 7 bullets. Six built items are not in them: Preferences window (HV-258, 274-276), Maximizer (HV-261), Loop Recorder folder (HV-262), bottom bar (HV-278), controllers list (HV-279), health-log line (HV-250a). This was his own call ("just publish v1.1.1") and is recorded in ROADMAP.

### 6. Traceability defect in the shipped tip commit
- Tip 92454913 is titled "Controller Manager: your controllers list (HV-277 provisional number: HV-276 family ...)". The register row for that work is HV-279, and HV-277 is a different row. Tracing HV-277 to this commit gives the wrong answer.

### 7. WITHDRAWN by the user (29 Nov): Samsung DeX idea, "can wait for much, much later"; not chased
- Typed as "(flight of fancy; phone app preferred)". No IDEAS-REGISTER or BACKLOG-v3 entry found for DeX. The guest phone app is recorded (HV-170). Low importance.

### 8. Quotes attributed to him with no matching typed words
- 18 quotes (BACKLOG lines 158, 159, 227, 244, 252, 255, 317; BACKLOG-v2 lines 102, 114, 127, 154; BACKLOG-v3 line 46; ROADMAP 252, 373, 381 and others) sit in quote marks beside his name but are not in any typed message I could read. Some are Claude's questions or Strategy's wording. "Looper / sequencer as a deck. analyse / rumenate / discuss / recommend." and "You can pre edit your effects. Making it easier to mix ..." look like dictation that reached the records another way (file or image); not proven.
- 42 further quotes (for example "this is better but the audio is almost 75% of the main mix", "also whats missing from all the loops ... is the volume dial for each loop", "5 of 5 loops playing now play stretched") are real relays of his sitting notes. The words exist only in Packaging or Strategy messages, so his original cannot be checked from transcripts. Trusted but unverified.
- Rows that say plainly there are no user words (HV-249, 250, 253, 256, 273) are honest: they are Strategy or DEV findings marked "proposed". HV-258 to HV-269 say "Strategy's wording, not his verbatim", with his approval of the list quoted. Fine.

### 9. WITHDRAWN by the user (29 Nov): MWBlite is not part of this project; he will handle it himself
- 32 of the 895 asks are about MWBlite (own project, routed to "MWBlite -Dev") have no rows in the planning repo. Not audited here.

### 10. Minor
- BACKLOG row HV-129 cites commit 1749e1f7, which is on no branch or tag (probably replaced in a rebase). Its other two cited commits are in the 1.1 line.
- `b70aa2cd` in many "released in v1.0" rows is the tested exe's sha256 prefix, not a git commit. Correct, but easy to mistake for one.
- Strategy's own 29 Nov row notes he said "publish 1.1.1" without reporting an on-screen look at candidate 4. Recorded openly; not a gap against his words.

## What checked out (sample-verified at a named commit)

| Claim | Check | Result |
|---|---|---|
| HV-261 Maximizer default ceiling -1.0 dB, old files keep -0.3 | v1.1.1 app/src/engine.rs:3767, mixer::DEFAULT_CEILING_DB, hv230_tests.rs | present |
| HV-262 Loop Recorder folder changeable | app/src/app.rs:2298 `loop_dir`; commits f7a2caed, 07b214bb, 3892d0cc | present |
| HV-240 hot machine slows live stems to half, never pauses | app.rs:4201 `live_stems_pace`; commit 13f7d0f4 | present |
| HV-257 Setup asks Keep or Start fresh; moves, never deletes, settings | install.rs:259 FRESH_YES; commit e56304cf | present |
| HV-263 and logo rules: plain "Harvesta" title, no installer tagline | commits f4fec571, a2ee4a46, e4479cab | present (capital H, Helvetica Light per his rule) |
| Build with asio,stems | CHANGELOG rc.56, handoff, candidate-gate README | documented (not re-run; no builds allowed) |
| Releases v1.0, v1.0.1, v1.0.2, v1.1, v1.1.1 | `git tag`; Cargo.toml 1.1.1 on main and release-1.1.1 | consistent with CHANGELOG |
| HV-104, HV-263, HV-182, HV-169 cited commits | `git cat-file`, `branch --contains` | exist on the stated branches (HV-182 is on v1.2-similar, not in 1.1.1, as planned) |
| Crate 0.0.1 tone-test build 99f467b | code/crate repo | exists; tone-test pass recorded 28 Nov |
| Crate design canvas copy | planning reference/design | crate.figcraft, .json, .png and crate-canvas-2026-11-27 present |
| No music file touched in 1.1.1 | commits 958f7b5f, e56304cf messages | stated in messages; not proved (that needs a full code audit) |

## Method and limits

- Extraction: user-type transcript entries only. Messages over 2,500 characters were truncated. Messages typed into other tools, or in folders other than these 8, are not included. Messages queued while Claude was busy appear as queue entries and relays; some may be missing from the 2,181.
- Matching is automated (word overlap and 4-gram match against ROADMAP, BACKLOG, BACKLOG-v2/v3, IDEAS-REGISTER, ARCHITECTURE, TECH-STRATEGY, NAMES, MODULES, handoffs, memory). A match shows an equivalent record exists; it does not prove the row says what he meant. The 106 unconfirmed rows were only partly hand-checked.
- Delivery was verified by sample (14 rows by commit, 6 features in code at the tag), not for all 895 asks. Test results and his acceptances were not re-checked beyond what rows state.
- Not done: no builds, no exe run, no laptops, no web access. The memory-file quote check was too noisy to report.


## Update: verification of the loose ends (29 Nov, later)

- **94 unconfirmed asks** (MWBlite excluded at the user's request) were checked against ROADMAP, BACKLOG, BACKLOG-v2/v3, IDEAS-REGISTER, specs, handoffs, memory and git: COVERED 57, SUPERSEDED by his own later words 12, acknowledgements only 13, PARTIAL 10, NO ROW 1, UNSURE 1. The PARTIAL, NO ROW and UNSURE items are TA-04 to TA-16 in `trace-audit-gaps-2026-11-29.md`.
- **60 quotes without a typed original** were traced: 25 are his (typed messages or his own test-sheet lines), 28 are Claude or Strategy wording inside quote marks, 2 are relayed only, 5 are unsourced (written by Claude in the 13 Nov planning conversation). See TA-22.
- **Gaps 4 (dynamic grid) was resolved**: the plan file records his 16 Nov rule. Gaps 1, 2, 3, 5, 6, 8 were passed to V1+ REQ and V2.0 REQ and are partly done: HV-300, HV-301, HV-302 now exist (not built); statuses fixed in BACKLOG commit 57a90fc, with one stale phrase left in HV-279 (TA-15).
- One new conflict: HV-302 (LEDs fall with the fader in both meter modes) against HV-292 (pre-fader default meter). See TA-03.
- The decision-ready list is `trace-audit-gaps-2026-11-29.md`. The table below is unchanged.

## Trace table (all 895 asks)

Match: V = his words quoted in the records; P = a row says the same in other words (best matching line, file:line); U = unconfirmed by keyword; T = trivial. Per-row delivery evidence is not filled in (see limits); use the sample section above.

| Product | V | P | U or T | Total |
|---|---|---|---|---|
| Crate | 33 | 61 | 17 | 111 |
| Harvesta | 284 | 197 | 43 | 524 |
| MWBlite | 1 | 17 | 14 | 32 |
| Other | 54 | 23 | 19 | 96 |
| V2/Combine | 68 | 26 | 13 | 107 |
| V3 | 16 | 7 | 2 | 25 |

| # | date | session | his words (short) | tag | product | match |
|---|---|---|---|---|---|---|
| 1 | 11-08 | e13b35e0 | a separate view or tool ( layout ) for music management | product-idea | Crate | P requirements\\BACKLOG-v2.md:112 |
| 2 | 11-08 | e13b35e0 | develop a separate tool ( non gig tool) specifically for music preparation and library management | product-idea | Crate | P requirements\\BACKLOG.md:154 |
| 3 | 11-08 | e13b35e0 | an option to normalise the song 'permanently' stretching and compressing the beat lengths of the song | product-idea | Crate | U |
| 4 | 11-08 | e13b35e0 | i prefer to normalise my tracks prior. | ethos | Crate | P requirements\\BACKLOG.md:240 |
| 5 | 11-09 | c73d39a4 | stem creation tool (as an option) running on the library on first scan, and also in the audio management tool | feature | Crate | V |
| 6 | 11-09 | c73d39a4 | the second view of Harvester is the audio file management and library management tool, which needs a name. | decision | Crate | P requirements\\BACKLOG.md:251 |
| 7 | 11-09 | c73d39a4 | the stem module and the big grid across the file... gives us the ability to add... the drum fill tool over the top | product-idea | Crate | P requirements\\BACKLOG-v2.md:112 |
| 8 | 11-09 | c73d39a4 | 'Crate' it is. | decision | Crate | V |
| 9 | 11-12 | e13b35e0 | incorporate SoulseekQt into the file manager, as a search manager that downloads directly into the library | product-idea | Crate | V |
| 10 | 11-12 | e13b35e0 | find song lists, spotify or beatport etc, and send that list to Crate>SearchManager that then downloads the files in your file type requirem | product-idea | Crate | V |
| 11 | 11-12 | e13b35e0 | Spotify playlist link is only to dowload the lists itself. not to download music. its to curate a playlist library. | constraint | Crate | V |
| 12 | 11-12 | e13b35e0 | curating the playlist, with track availability status marker for if the track is there, scheduled to download, analyse or otherwise. | feature | Crate | V |
| 13 | 11-12 | c73d39a4 | still unsure about V2-058, the Soulseek search proposal. ill take your recommendation | decision | Crate | P requirements\\BACKLOG-v2.md:79 |
| 14 | 11-13 | a2c5a833 | crate would also be a module and separate as well. Crate would be tightly connected to Harvester | decision | Crate | P requirements\\BACKLOG-v2.md:115 |
| 15 | 11-13 | a2c5a833 | crate... could also handle all the other audio types... single file manager that handles all the audio files and all of the recordings | product-idea | Crate | V |
| 16 | 11-13 | a2c5a833 | we'd probably need to get an audio file editor | feature | Crate | V |
| 17 | 11-13 | a2c5a833 | Crate's library of audio... being able to use them in the sampler... make its library available to all the modules. | product-idea | Crate | V |
| 18 | 11-13 | a2c5a833 | we need to manage our own database... as many fields as required for Serato, rekordbox, Traktor, VirtualDJ, Mixxx, Engine DJ, Pioneer, Ablet | feature | Crate | V |
| 19 | 11-13 | a2c5a833 | On export... a tool that produces an export location... cue points in the format that those applications need | feature | Crate | P requirements\\BACKLOG-v2.md:115 |
| 20 | 11-13 | a2c5a833 | Cues are written to copies, correct. Never into originals. The originals stay as they are | constraint | Crate | V |
| 21 | 11-13 | a2c5a833 | I will press export, and then that will push to an external location for me to then grab and move out. Same for Pioneer USB | feature | Crate | V |
| 22 | 11-15 | 69393020 | Crate would help me build my library, set my playlists, organize my music... trim them, edit them, add cue points, similar to Rekordbox | product-idea | Crate | V |
| 23 | 11-15 | 69393020 | share those packages with Crate on my Yoga | product-idea | Crate | V |
| 24 | 11-15 | d73e73e1 | harvesta handles basic functions for attributing songs to discs, Crate has all the mature features for printing etc. | decision | Crate | V |
| 25 | 11-15 | a2c5a833 | The crate should be handling one library per laptop... one set of audio files indexed under one library. | decision | Crate | V |
| 26 | 11-15 | a2c5a833 | I prefer the library to go into the document music folder. | decision | Crate | V |
| 27 | 11-16 | e13b35e0 | getting controller support for CDJs so they can play a Harvester, or maybe even connecting directly to Crate instead of Record Box | product-idea | Crate | V |
| 28 | 11-16 | e13b35e0 | Understanding the library format so that we can then produce things that would go onto USB stick | feature | Crate | V |
| 29 | 11-16 | a2c5a833 | Crate can remaster the song, adjusting the beat... tempo locked forever | feature | Crate | V |
| 30 | 11-16 | a2c5a833 | performance capture... go over to Crate, load up the gig session view, look at the mix... see all the performance capture over the audio | feature | Crate | P requirements\\BACKLOG-v2.md:114 |
| 31 | 11-16 | a2c5a833 | performance capture 2 approaches: (1) full recorded mixed audio file; (2) original tracks loaded and capture re-applies in replay mode to po | feature | Crate | P requirements\\BACKLOG-v2.md:141 |
| 32 | 11-16 | a2c5a833 | agree with your 'repo' recommendation. but Crate is more urgent than the other tools to follow. | decision | Crate | V |
| 33 | 11-17 | e13b35e0 | song requested that doesn't exist... register... grab that file from SoulSeek... Crate running in the background | feature | Crate | P requirements\\BACKLOG-v2.md:149 |
| 34 | 11-17 | e13b35e0 | integrate with Spotify or another streaming app... take requests, pull songs for playback | product-idea | Crate | U |
| 35 | 11-17 | e13b35e0 | pull the whole song, buffer it, then work on that... tempo, key lock, stems wouldn't work live on a stream | constraint | Crate | P requirements\\BACKLOG.md:215 |
| 36 | 11-17 | e13b35e0 | integrate something into Crate that would extend all of these music streaming services | product-idea | Crate | P memory\\guest-phone-app-draft.md:19 |
| 37 | 11-17 | e13b35e0 | wedding party sends guests a request for songs... register/playlist sent to the DJ, put into everyone's phones | feature | Crate | P memory\\guest-phone-app-draft.md:19 |
| 38 | 11-17 | e13b35e0 | missing request... fetch it later through Crate's Soulseek search as planned, and yes, I approve it | decision | Crate | V |
| 39 | 11-17 | e13b35e0 | DJ can enable Wi-Fi and have crate go and seek the file live; a setting | feature | Crate | P requirements\\ROADMAP.md:222 |
| 40 | 11-17 | e13b35e0 | auto download goes into the inbox; boxed into a folder for the gig and into the request list playlist, marked downloaded | feature | Crate | P requirements\\BACKLOG.md:151 |
| 41 | 11-17 | e13b35e0 | Crate: entire library, playlists per vibe, prep and plan for a gig with several playlists, marked specific songs | feature | Crate | U |
| 42 | 11-17 | e13b35e0 | page dedicated to the Smith's family wedding... wedding queue register sent to them... replicated over to the phone server | feature | Crate | P memory\\guest-phone-app-draft.md:27 |
| 43 | 11-17 | e13b35e0 | New Year's Eve gig plan: multiple playlists across the night; different DJs send playlists into the gig plan | feature | Crate | P requirements\\ROADMAP.md:223 |
| 44 | 11-18 | a2c5a833 | "Crate feature additions. digdeeper.fm either connect to or borrow. or both" | feature | Crate | P requirements\\ROADMAP.md:263 |
| 45 | 11-18 | a2c5a833 | "use a library... Discogs... for label links, images... metadata... to pad out, to fill out the library. In both Harvester and also in Crate | feature | Crate | V |
| 46 | 11-19 | a2c5a833 | "Add cratebridge.app as research for 'Crate'" | process | Crate | V |
| 47 | 11-19 | a2c5a833 | "add [Warp Me] as research for beatgrid mapping for audio with moving tempo." | feature | Crate | V |
| 48 | 11-22 | aac93272 | "find the fastest model for live stem decode... long term stems integrate Photon into the crate tool." (Option 2) | decision | Crate | U |
| 49 | 11-23 | e13b35e0 | "main priority, and by a long way, is to get Crate effective and efficient" (CraftAnything scans: Serato Studio, NI Machine 3, rekordbox) | ethos | Crate | P requirements\\ROADMAP.md:353 |
| 50 | 11-25 | aa7fc9a1 | "While waiting you can look at the backlog for items in next versions. Or backlog of things in v2. Ie crate" | process | Crate | V |
| 51 | 11-25 | aa7fc9a1 | "draw the line at 1.1 release. split the devs in two, 2 on Harvester and 2 for Crate." | decision | Crate | V |
| 52 | 11-25 | aa7fc9a1 | "don't have to develop it twice, that it works on the future architecture of Harvester and Crate and combine all together." (shared architec | ethos/decision | Crate | V |
| 53 | 11-25 | e13b35e0 | "recommendation for the 'CraftAnything projects' and applying them to the Combine project" ; "stop the Mixxx build... Dig deeper only on rek | decision | Crate | U |
| 54 | 11-25 | aa7fc9a1 | "deep dive on Craft Anything and what we need for Crate." | process | Crate | P requirements\\BACKLOG.md:136 |
| 55 | 11-27 | aa7fc9a1 | "when can we get a visual representation of 'crate' and/or begin the design phase for it?" | process | Crate | P requirements\\BACKLOG.md:179 |
| 56 | 11-27 | e13b35e0 | "I do want the built-in editor... new file by default and replace on say so... keep the original" (configurable in settings) | feature | Crate | P requirements\\BACKLOG-v2.md:112 |
| 57 | 11-27 | e13b35e0 | "ability to edit the metadata... cue points and loops, as well as meta information and the album art" | feature | Crate | U |
| 58 | 11-27 | e13b35e0 | "ability to choose between Audacity and Soundcraft... Audacity as being the default for now." (external editor handoff) | feature | Crate | U |
| 59 | 11-27 | e13b35e0 | "guideline is taking a single audio file and trimming it, tuning it, filtering it... rather than mixing and multi-mixing multiple tracks." | constraint | Crate | U |
| 60 | 11-27 | e13b35e0 | "We don't store or package these applications. We reference the original files in their original locations" ; installer guide configures and | constraint | Crate | P requirements\\BACKLOG-v2.md:112 |
| 61 | 11-27 | aa7fc9a1 | "Audacity 4.0.2 is good, and then we need a really light but up-to-date one... OcenAudio" (Wave Shop out if no MP3) | decision | Crate | P requirements\\BACKLOG-v2.md:112 |
| 62 | 11-27 | aa7fc9a1 | "Each laptop would have one library... network connectivity sync would be good. First stage... choose the device and look at the library on  | feature | Crate | P requirements\\BACKLOG.md:102 |
| 63 | 11-27 | aa7fc9a1 | "mark it 'edited in Crate only'" ; revert to original: yes | feature | Crate | P requirements\\BACKLOG.md:194 |
| 64 | 11-27 | aa7fc9a1 | "open up the design tool within Claude and sketch out as best of a detailed user interface... This is not nearly good enough." | process | Crate | P requirements\\BACKLOG.md:102 |
| 65 | 11-27 | aa7fc9a1 | "If a song doesn't have a stem, then stems shouldn't show... a button that says converts to stems... zoomed-in view should not be separate t | feature | Crate | P requirements\\BACKLOG.md:227 |
| 66 | 11-27 | aa7fc9a1 | "I want to be sure that not every song automatically creates a stem" ; multi-select or right-click to stem; "limits and notifications" | constraint | Crate | P requirements\\BACKLOG-v2.md:112 |
| 67 | 11-27 | aa7fc9a1 | "stems... rescanning or editing... clean up the vocals if there was bleeding" (de-bleed, de-reverb, de-noise) | feature | Crate | P requirements\\ROADMAP.md:430 |
| 68 | 11-27 | aa7fc9a1 | "condense the waveform, the stems display, by about a third... another row of buttons, or dials" ; expansion beyond floating window noted | ui | Crate | P requirements\\BACKLOG.md:227 |
| 69 | 11-27 | aa7fc9a1 | "Separation of the buttons, maybe some icons... Let's not duplicate." (mute/solo in both places) | ui | Crate | U |
| 70 | 11-27 | aa7fc9a1 | "applies to... and the cleanup section for de-bleed, de-reverb, and de-noise can be merged together as a single element... buttons smaller" | ui | Crate | U |
| 71 | 11-27 | aa7fc9a1 | "we need another [panel] for song information... all the editable fields that Tractor and Recordbox... file size, what audio format" | feature | Crate | P requirements\\BACKLOG-v2.md:112 |
| 72 | 11-27 | aa7fc9a1 | "If either of these panels have no information, I'm happy to leave them having no content. So there's nothing hidden" | ui | Crate | P requirements\\BACKLOG.md:227 |
| 73 | 11-27 | aa7fc9a1 | "right-click and column header should select the column picker" | ui | Crate | P requirements\\BACKLOG-v2.md:286 |
| 74 | 11-27 | aa7fc9a1 | "do a 360 review and do a gap analysis... What's our blind spot?" (Rekordbox/Serato/Traktor file mgmt) | process | Crate | P requirements\\BACKLOG.md:194 |
| 75 | 11-27 | aa7fc9a1 | "really good installer process... setup guide... asking where they currently locate their audio files... recommendation that our library loc | feature | Crate | P requirements\\BACKLOG.md:155 |
| 76 | 11-27 | aa7fc9a1 | "library location should not be in a place where OneDrive or any other cloud storage... C drive, Crate library as a folder directly under th | constraint | Crate | P requirements\\BACKLOG-v2.md:102 |
| 77 | 11-27 | aa7fc9a1 | "user has an option to pick all of their music files in all of the different locations (USB, network, C, D, cloud)... script to migrate... c | feature | Crate | P requirements\\BACKLOG-v2.md:179 |
| 78 | 11-27 | aa7fc9a1 | "you're not allowed to touch any music files during initial development phase. But now... the user... allowed to make those changes using ou | decision | Crate | V |
| 79 | 11-27 | aa7fc9a1 | "quick scan of the known locations on the host computer to identify any music that's laying around" | feature | Crate | U |
| 80 | 11-27 | aa7fc9a1 | "ability to convert... re-encode... a panel on the edit page... 'format'... file type, quality of the encode" in-house | feature | Crate | P requirements\\BACKLOG-v2.md:112 |
| 81 | 11-27 | aa7fc9a1 | "I essentially want everything from 1 to 14 introduced." (14 gaps) | decision | Crate | U |
| 82 | 11-27 | aa7fc9a1 | "include all of the trimming, cutting, and editing features... over to the grid and queue editor for the song, the floating window" (not sep | ui | Crate | P requirements\\BACKLOG-v2.md:112 |
| 83 | 11-27 | aa7fc9a1 | "gig preparation... time slots... Midday, afternoon, evening, night... each has track lists... multi-hour, multi-window, multi-playlist" | feature | Crate | P requirements\\ROADMAP.md:445 |
| 84 | 11-27 | aa7fc9a1 | "There is no DJ mode or crate mode. There is Harvester viewing crate's library. Essentially, two applications using the same library." | decision | Crate | P requirements\\BACKLOG-v2.md:162 |
| 85 | 11-27 | aa7fc9a1 | "Duplicates found later. Create removes them by itself. No, ask first." | decision | Crate | P memory\\no-music-file-changes.md:30 |
| 86 | 11-27 | aa7fc9a1 | "I don't want to go to light at all." (dark only) ; "keyboard shortcuts as per Tractor" | ui/decision | Crate | P requirements\\BACKLOG-v2.md:300 |
| 87 | 11-27 | aa7fc9a1 | "audio interface selection... for the pre-listen... most often be headphones" | feature | Crate | U |
| 88 | 11-27 | aa7fc9a1 | "folder layout default... music, artist, and then the name of the song. Option A." ; "After the setup copy, offer a cleanup of the original. | decision | Crate | P requirements\\BACKLOG.md:197 |
| 89 | 11-27 | aa7fc9a1 | "SoulSeek... preference page for the account settings so we can sign in" | feature | Crate | P requirements\\BACKLOG-v2.md:79 |
| 90 | 11-27 | aa7fc9a1 | "Gig copy to the gig laptop... over the home network first... option... USB stick transfer" | feature | Crate | V |
| 91 | 11-27 | aa7fc9a1 | "Any mix recordings made in Harvester should be viewable... in Crate, and recorded to the Crate library... a recordings [folder]" | feature | Crate | P requirements\\BACKLOG.md:101 |
| 92 | 11-27 | aa7fc9a1 | "Stems storage limit. We need to monitor that... never default to turning everything into a stem... crash the C drive" | constraint | Crate | P requirements\\BACKLOG.md:217 |
| 93 | 11-27 | aa7fc9a1 | "separate installers for Crate and Harvester. I don't want to mix them up." ; Harvester prefs/installer can point to the Crate library | decision | Crate | V |
| 94 | 11-27 | aa7fc9a1 | "Updates by Crate will update by itself in the same way that Harvester does... wait for a quiet period" ; Crate backs off when Harvester pla | feature | Crate | P requirements\\BACKLOG-v2.md:179 |
| 95 | 11-27 | aa7fc9a1 | "Crate... automatically start to curate a cleaner folder structure and then remove files from the rest of the place" (option B) | decision | Crate | P requirements\\BACKLOG-v2.md:179 |
| 96 | 11-27 | aa7fc9a1 | "the Yoga is also the minimum spec for the Crate as well." | constraint | Crate | V |
| 97 | 11-27 | aa7fc9a1 | "we should be looking to create code for the first version of Crate, version 0.0.1." | decision | Crate | P requirements\\BACKLOG.md:194 |
| 98 | 11-27 | aa7fc9a1 | 14 gaps: "bulk tag cleanup. Yep. I want it." ; real quality scan of MP3/FLAC/WAV, "I don't want to take it from a tag" ; fill tags from file | feature | Crate | P requirements\\ROADMAP.md:456 |
| 99 | 11-27 | aa7fc9a1 | "Artwork should be only on single music file view, not in a grid and not in the browser view." ; album low priority | ui | Crate | P requirements\\ROADMAP.md:456 |
| 100 | 11-27 | aa7fc9a1 | "pin some of the favorite playlists... Let's not rebuild the world." ; "safe eject of drives from crate" | feature | Crate | P requirements\\ROADMAP.md:456 |
| 101 | 11-27 | aa7fc9a1 | "stretch and squeeze the beat grid"; sort hot cues by time; energy shown alongside the track | feature | Crate | P requirements\\ROADMAP.md:456 |
| 102 | 11-27 | aa7fc9a1 | lyrics: "only a background information... I don't want to see them while I'm playing music" | decision | Crate | P requirements\\BACKLOG.md:240 |
| 103 | 11-27 | aa7fc9a1 | "When you set a loop and you tag it with a queue mark... the loop to initiate and play." (cue-triggered loop; set in Crate, play in Harvesta | feature | Crate | V |
| 104 | 11-27 | aa7fc9a1 | "keep developing crate for now" ; "lets do Crate's first sound test on the mini PC." | process | Crate | P requirements\\BACKLOG-v2.md:75 |
| 105 | 11-28 | aa7fc9a1 | Tactics video: "section detection and named queues... first beat, first drop, first breakdown... auto queue and make it mixable" | feature | Crate | U |
| 106 | 11-28 | aa7fc9a1 | "rearranging the song based off when you prefer to have the elements start and stop. Preserving the original song, preserving the stems" (st | feature | Crate | P requirements\\IDEAS-REGISTER.md:748 |
| 107 | 11-28 | aa7fc9a1 | "any tool that we review is an inspiration, not a copy" ; six work streams split across 1.2/1.3 and Crate 0.1-0.3 | ethos/decision | Crate | P requirements\\BACKLOG-v2.md:102 |
| 108 | 11-28 | aa7fc9a1 | "look at each of the packages and the work streams... individually... design... and how they're integrated" | process | Crate | P requirements\\BACKLOG.md:156 |
| 109 | 11-28 | aa7fc9a1 | "enhance per deck... turn up the punch, brighten the song... save those settings to the song profile... as additional metadata... rather tha | feature | Crate | U |
| 110 | 11-28 | aa7fc9a1 | "re-engineering, remastering... saved as the DJ edit going forward." | feature | Crate | U |
| 111 | 11-28 | aa7fc9a1 | research: Aural-Beat-Studio ("assist in problem solving"), DropLab, Mixed In Key Pro | process | Crate | U |
| 112 | 11-03 | 819acb52 | this app is being (currently) developed by artcrafts 'craft anything' | process | Harvesta | U |
| 113 | 11-03 | 819acb52 | lets work to getting a like for like app working first. review the existing Traktor pro 4 application with REA. | decision | Harvesta | P requirements\\BACKLOG.md:102 |
| 114 | 11-03 | 819acb52 | ensuring that usability and functionality is near 100%. | ethos | Harvesta | U |
| 115 | 11-03 | 819acb52 | run both Harvesta PRO and Traktor PRO on my laptop with my XONE DB2 and (2 x) Taktor X1 and be able to perform a 3 hour DJ mix with no lost  | decision | Harvesta | P memory\\harvesta-gig-goal.md:13 |
| 116 | 11-03 | 819acb52 | Direct USB | decision | Harvesta | V |
| 117 | 11-03 | 819acb52 | run/offload subtasks in lesser agents to conserve claude usage | process | Harvesta | U |
| 118 | 11-03 | 819acb52 | a midi mapping tool which includes a method to add / update hardware and associate them with Traktor. | feature | Harvesta | P requirements\\BACKLOG.md:179 |
| 119 | 11-03 | 819acb52 | a way for traktor to pick the device up and configure the external multiple channels to internal decks. | feature | Harvesta | P requirements\\BACKLOG.md:155 |
| 120 | 11-04 | 819acb52 | is there anyway that we can use that as the research and test machine | decision | Harvesta | P requirements\\BACKLOG.md:102 |
| 121 | 11-04 | 819acb52 | is there a cleaner way to control the test process on the laptop from the minipc | process | Harvesta | P requirements\\BACKLOG-v2.md:102 |
| 122 | 11-04 | 819acb52 | the '042025-Settings.tsi' file is my configuration settings for tractor that configures the xone and control devices | constraint | Harvesta | P requirements\\BACKLOG.md:102 |
| 123 | 11-04 | 819acb52 | run all 4 items concurrently. proceed | process | Harvesta | P requirements\\BACKLOG.md:52 |
| 124 | 11-04 | 5269f250 | can we Reverse Engineer the Driver for the xone db2. update it and make it rock solid for my use case. | feature | Harvesta | U |
| 125 | 11-04 | 819acb52 | how do i import the NML file ? | feature | Harvesta | P requirements\\BACKLOG-v2.md:60 |
| 126 | 11-04 | 819acb52 | (1) I dont have a jog wheel. (2) controllers arent working | bug | Harvesta | U |
| 127 | 11-04 | 819acb52 | the beatsync function doesnt work.. the start of the track B should be aligned to the beat grid of track A. | bug | Harvesta | P requirements\\BACKLOG.md:204 |
| 128 | 11-04 | 819acb52 | while the decks are playing i power the mixer down, all music stops. then when i power the mixer up nothing happens | bug | Harvesta | P requirements\\BACKLOG.md:102 |
| 129 | 11-04 | 819acb52 | if my trigger was 2ms off then the overlap is 2 ms out... harvesta does not correct. | bug | Harvesta | P requirements\\BACKLOG.md:197 |
| 130 | 11-04 | 819acb52 | Ill pause MWBlite and leave the desktop to you. perform full test, including audio. | process | Harvesta | P requirements\\BACKLOG-v2.md:102 |
| 131 | 11-04 | 819acb52 | A didnt auto set to tempo master. | bug | Harvesta | P requirements\\BACKLOG.md:90 |
| 132 | 11-04 | 819acb52 | Im still unsure how auto master should work OR how it works now on harvesta. | feature | Harvesta | P requirements\\BACKLOG.md:149 |
| 133 | 11-04 | 819acb52 | can we have a splash screen start while the app loads in the background... within milliseconds... with the Harvesta Logo and application det | feature | Harvesta | P requirements\\BACKLOG.md:102 |
| 134 | 11-04 | 819acb52 | from gemini can we ask for a a visual pack? | process | Harvesta | P requirements\\BACKLOG.md:179 |
| 135 | 11-04 | 819acb52 | add the images to reference/brand/ | process | Harvesta | P requirements\\BACKLOG.md:257 |
| 136 | 11-04 | 49ece97e | Harvesta-Reqs. we need to add this to a github repo. | process | Harvesta | P requirements\\BACKLOG.md:90 |
| 137 | 11-04 | 49ece97e | the app itself need 'latest version' checker and then an option to update, and also auto-update. | feature | Harvesta | P requirements\\BACKLOG.md:72 |
| 138 | 11-04 | 49ece97e | (1) Id like a modern install wizard. | ui | Harvesta | V |
| 139 | 11-04 | 49ece97e | the wizard should call out dependencies, based on hardware configuration and requirements to run | feature | Harvesta | U |
| 140 | 11-04 | 49ece97e | the app should install in C:\Program Files\harvesta. | constraint | Harvesta | P requirements\\BACKLOG-v2.md:79 |
| 141 | 11-04 | 819acb52 | I want this chat (Harvesta-dev) to be dev and test. and the 'Harvesta-Reqs' to be strategy and requirements gathering. | process | Harvesta | V |
| 142 | 11-04 | 819acb52 | I want to control the requirements and the delivery.. | process | Harvesta | V |
| 143 | 11-05 | 49ece97e | From now on, this chat is a requirements gathering and strategy chat | process | Harvesta | V |
| 144 | 11-05 | 49ece97e | (1) there is no proverbial gig. (2) gig ready means 'perforfmance ready. which includes stability and software performance | ethos | Harvesta | P requirements\\BACKLOG.md:210 |
| 145 | 11-05 | 49ece97e | how does NI Traktor handle X1 connectivity? i want as close to that solution as possible. | feature | Harvesta | P requirements\\BACKLOG.md:102 |
| 146 | 11-05 | 49ece97e | Proprietary (free) | decision | Harvesta | P requirements\\BACKLOG.md:77 |
| 147 | 11-05 | 49ece97e | the 'decks layout' and the 'Mixer' tabs dont function as Traktor. when i select and deselect option the main layout does not respond | bug | Harvesta | U |
| 148 | 11-05 | 49ece97e | where is my requriement to un-loop when hitting the loop button '4' or '8'? | feature | Harvesta | V |
| 149 | 11-05 | 49ece97e | the scrolling waveform seems alittle grainy and jittery.. make it smooth and hi-res | bug | Harvesta | V |
| 150 | 11-05 | 49ece97e | loading songs onto the deck quickly. | feature | Harvesta | P requirements\\BACKLOG.md:215 |
| 151 | 11-05 | 49ece97e | when a new version is installed. the wizard/install script should remove all older versions of the app. | feature | Harvesta | V |
| 152 | 11-05 | 49ece97e | contrast the waveform section, making it the background darker to add a little depth and separation | ui | Harvesta | P requirements\\BACKLOG.md:94 |
| 153 | 11-05 | 49ece97e | when i select to remove the tempo slider the waveform field and other elements should resize, expanding into the empty space. | ui | Harvesta | V |
| 154 | 11-05 | 819acb52 | #121212+divider | ui | Harvesta | V |
| 155 | 11-05 | 819acb52 | v.3.100 available. but the buttons to install and restart didnt /dont work | bug | Harvesta | P requirements\\BACKLOG.md:90 |
| 156 | 11-05 | 819acb52 | it actually restarted in the background with the old version ontop | bug | Harvesta | P requirements\\BACKLOG.md:93 |
| 157 | 11-05 | 819acb52 | In traktor the layout is predicated on whether an external mixer is set or not. Its separately configurable. | feature | Harvesta | V |
| 158 | 11-05 | 819acb52 | I just happen to prefer this style of layout as the internal mixer is defunct when im mixing with my xone db2. | ethos | Harvesta | V |
| 159 | 11-05 | 49ece97e | when i record a mix.. i cant find the recorded file | bug | Harvesta | V |
| 160 | 11-05 | 49ece97e | IF sync is enabled, then it should be enabled for the next tracks until its disabled manually. | feature | Harvesta | V |
| 161 | 11-05 | 819acb52 | error message on haarvesta.. audio device not responding. / harvesta stalled | bug | Harvesta | P requirements\\BACKLOG.md:93 |
| 162 | 11-05 | 819acb52 | just make sure the laptop and minipc stay alive for you. cos im going to sleep now. | process | Harvesta | P requirements\\BACKLOG.md:106 |
| 163 | 11-05 | 5269f250 | use this as a downloadable resource for REA. I need (1) a summary of the actual problem. (2) a full and complete solution to eradicate this  | decision | Harvesta | P requirements\\BACKLOG.md:106 |
| 164 | 11-05 | 5269f250 | i dont care how long it takes and how complicated the solution. | ethos | Harvesta | V |
| 165 | 11-05 | 5269f250 | this chat is to identify, research and plan which will then be sent to 'harvesta-dev' for executiion. | process | Harvesta | P requirements\\BACKLOG.md:197 |
| 166 | 11-05 | 5269f250 | can we change things to use more than just a USB 2 hub... usb2 is hard to find. | constraint | Harvesta | P requirements\\BACKLOG.md:102 |
| 167 | 11-06 | 819acb52 | Cant you do the firmware update | process | Harvesta | P requirements\\BACKLOG.md:102 |
| 168 | 11-06 | 49ece97e | Communicate with the 'DB2 firmware/driver analysis' chat, ensuring it passes its analysis and requirements here to you. And not the dev chat | process | Harvesta | P requirements\\BACKLOG.md:102 |
| 169 | 11-06 | 49ece97e | the Waveforms are a a strange colour. in Traktor, the bass heavy sounds are coloured in red where the Treble sounds come through as blue. | ui | Harvesta | V |
| 170 | 11-06 | 5269f250 | I dont want ANY stalls ever. the solution we put forward must mitigate that completely (100%), no exceptions and no half way fixes. | ethos | Harvesta | V |
| 171 | 11-06 | 49ece97e | Im not buying any new hardware or additional components, im not spending any money, do better. | constraint | Harvesta | V |
| 172 | 11-06 | 819acb52 | lets not perform another soak for now.. run a test window tomorrow night (sunday night) testing a series of things. | process | Harvesta | P requirements\\BACKLOG.md:102 |
| 173 | 11-06 | 49ece97e | what else can be developed really rapidly... so that we have alot of changes to test on sunday night. I want rapid extreme ans fast developm | process | Harvesta | U |
| 174 | 11-06 | 49ece97e | Once I OK on each of the development options (or plan) here with you. I give you permission to direct Dev's chat so I dont have to prompt it | process | Harvesta | V |
| 175 | 11-06 | 49ece97e | I also give you permssion to spin off subagents for both yourself and DEV | process | Harvesta | V |
| 176 | 11-06 | 49ece97e | you dont need to ask me for permissions to install the next version to the laptop. | process | Harvesta | V |
| 177 | 11-06 | 49ece97e | request. remove all references to 'cafe' and/or 'bakery' | constraint | Harvesta | V |
| 178 | 11-06 | 49ece97e | deleting moving and updating any of the existing and old content is no issue... no changes to existing music files | constraint | Harvesta | V |
| 179 | 11-06 | 49ece97e | the music library folder must stay as it was before this project began. | constraint | Harvesta | V |
| 180 | 11-06 | 49ece97e | I want to aggresively keep DEV delivering until sunday night. | process | Harvesta | P requirements\\BACKLOG.md:102 |
| 181 | 11-06 | 49ece97e | skip soaking. I want you to perform very short tests yourself and then proceed with the next task. ( under 2 mins ) . loop until finished. | process | Harvesta | V |
| 182 | 11-06 | 49ece97e | for drivers and configuration, use the best tool for best audio performance and software performance. | ethos | Harvesta | V |
| 183 | 11-06 | 49ece97e | do everything you can to progress this to a release candidate ready for user testing, who is me. | process | Harvesta | V |
| 184 | 11-07 | 49ece97e | do another visual pass of Traktor Pro 4 (pixel for pixel) and upgrade harvest to match it. i want 100% accuracy. | ui | Harvesta | V |
| 185 | 11-07 | 49ece97e | pass these tasks to much lower agents.. im running out of tokens/credits tonight | process | Harvesta | V |
| 186 | 11-08 | 49ece97e | you and DEV can now proceed on all fronts developing aggressively | process | Harvesta | P requirements\\BACKLOG.md:286 |
| 187 | 11-08 | 49ece97e | on the X1s the rotary encorder knobs to select music, (1) i want right to scroll right or down. | feature | Harvesta | V |
| 188 | 11-08 | 49ece97e | the browser should scroll as i scoll down the list of songs to pick | feature | Harvesta | V |
| 189 | 11-08 | 49ece97e | when the scroll over a song that it presents fully visible. | bug | Harvesta | V |
| 190 | 11-08 | 49ece97e | the list font is a little large. perhaps smaller font... or ensuring the configuration page has the settings to change font sizes. | ui | Harvesta | V |
| 191 | 11-08 | 49ece97e | on the loops currently there is ...4,8,16,32.. I also like 64. | feature | Harvesta | V |
| 192 | 11-08 | e13b35e0 | for anything that adds visual cues in harvesta, id like a setting to turn the visual markers on or off. | feature | Harvesta | P requirements\\BACKLOG-v2.md:15 |
| 193 | 11-08 | 49ece97e | my gig laptop, a separate laptop already runs traktor pro 4, and never goes online and is safegaurded. | constraint | Harvesta | V |
| 194 | 11-08 | 49ece97e | I cant do effects audio tests tonight. that will have to go to Dev to perform tests itself, then ill do usability tests another day. | process | Harvesta | V |
| 195 | 11-08 | 49ece97e | I dont mind adding to and editing the music on the x2 carbon laptop. Just dont delete the songs. | constraint | Harvesta | V |
| 196 | 11-08 | 49ece97e | loading into playing decks doesnt work (rotary encoder to select songs) even though the option is unticked in config page. | bug | Harvesta | V |
| 197 | 11-08 | 49ece97e | some songs that load sometimes dont mark the first beat on the grid.. its 2 or 3 beat late. | bug | Harvesta | V |
| 198 | 11-08 | 49ece97e | the waveforms still arnt as crisp or as dynamic as traktor. | ui | Harvesta | V |
| 199 | 11-08 | 49ece97e | the first 2 tracks load fast... the last couple seem to take 1.5-2 seconds to load | bug | Harvesta | P requirements\\BACKLOG.md:240 |
| 200 | 11-08 | 49ece97e | played the audio file.. it was empty (recorder) | bug | Harvesta | P requirements\\BACKLOG.md:149 |
| 201 | 11-08 | 49ece97e | the levels are a little off and the waveform is not as full as it could be visually (recorder) | bug | Harvesta | V |
| 202 | 11-08 | 49ece97e | when tracks end, the red bar continues to flash. I thought i had the setting off for that feature. its annoying. | bug | Harvesta | V |
| 203 | 11-08 | 49ece97e | traktors way to handle these settings is cumbersome... we may need to come up with an alternative more improved way. | product-idea | Harvesta | V |
| 204 | 11-08 | 49ece97e | i have issues with CUEing on the mixer. I should be able to turn the dial for CUE<>MIX and isolate one of the other.. or blend the two. | bug | Harvesta | U |
| 205 | 11-08 | 49ece97e | the deck layout is slightly off. section on each deck is no the right colours | ui | Harvesta | V |
| 206 | 11-08 | 49ece97e | refining the system that produces the waveform as well as the visual presentation of the waveforms ( colour, dynamism) | ui | Harvesta | V |
| 207 | 11-08 | 49ece97e | the configuration panel also has some items missing... id like a close look feel and function to traktor pro 4 inthere too. | ui | Harvesta | V |
| 208 | 11-08 | 49ece97e | For waveform colour and gradient testing. Choose a dynamic song with strong visual colour range. | process | Harvesta | P requirements\\BACKLOG.md:240 |
| 209 | 11-08 | 819acb52 | im going to bed soon... ask for all the permissions you need before im gone. | process | Harvesta | P requirements\\BACKLOG.md:102 |
| 210 | 11-08 | 49ece97e | at this pace when do you think we will have v1.0 and v2.0 | decision | Harvesta | U |
| 211 | 11-08 | 49ece97e | 46mb to 872mb... is there anything in traktor nafarious, or hidden in the app? like call home features or data tracking ? | product-idea | Harvesta | U |
| 212 | 11-08 | c73d39a4 | status of like for like: stems model; iZotope engine; streaming services and no bundled drivers; driver interface; crash report handler. | feature | Harvesta | P requirements\\BACKLOG.md:156 |
| 213 | 11-08 | c73d39a4 | i would like crasher reporter to somehow send data back to this chat, so we can analyze and fix | feature | Harvesta | V |
| 214 | 11-08 | c73d39a4 | create a build and dev plan for the next 8 hours that doesnt involve my input. | process | Harvesta | V |
| 215 | 11-08 | c73d39a4 | if you want the laptop and minipc to work on. you need to keep the devices alive. | process | Harvesta | P requirements\\BACKLOG.md:102 |
| 216 | 11-08 | c73d39a4 | forget the truant song. its not important. | decision | Harvesta | U |
| 217 | 11-09 | c73d39a4 | the spectrum waveform seems ok... the zoom level for the waveforms is good too on rc29. and yes build stems. | decision | Harvesta | V |
| 218 | 11-09 | c73d39a4 | Demucs, private use | decision | Harvesta | P requirements\\BACKLOG.md:77 |
| 219 | 11-09 | c73d39a4 | i cant tell the qaulity of the stems examples... is there another to example the quality objectively ? | process | Harvesta | U |
| 220 | 11-09 | c73d39a4 | I think we need both options to be able to truly tune it. | decision | Harvesta | V |
| 221 | 11-09 | c73d39a4 | I need to add midi support for "Numark Mixtrack pro fx" | feature | Harvesta | V |
| 222 | 11-09 | c73d39a4 | why is the X1 Carbon slow at it? (stem creation) | bug | Harvesta | P requirements\\BACKLOG.md:83 |
| 223 | 11-09 | c73d39a4 | is there a really effective strategy for high qaulity stems? laptop based approach | product-idea | Harvesta | P requirements\\BACKLOG.md:151 |
| 224 | 11-09 | c73d39a4 | is there a way to learn, leverage, REA the rekordbox and Serato stem algorythm... shorten the length of time yet keep the quality high | product-idea | Harvesta | V |
| 225 | 11-09 | c73d39a4 | thinking completely out of the box... what other approach could we use to create Stems efficiently and even live | product-idea | Harvesta | V |
| 226 | 11-09 | c73d39a4 | keeping the option alive for live scanning and converting stems for anything new to the library that gets played instantly. | feature | Harvesta | V |
| 227 | 11-09 | c73d39a4 | initial load of a stem being low quality, and then over time... gets better in quality... a second pass or a third pass | feature | Harvesta | V |
| 228 | 11-09 | c73d39a4 | Im happy to bring some things foward from V2.0 to make stems work properly (v1.1) | decision | Harvesta | V |
| 229 | 11-09 | c73d39a4 | Approve v1.1 plan | decision | Harvesta | V |
| 230 | 11-09 | c73d39a4 | Keep, experimental | decision | Harvesta | V |
| 231 | 11-09 | 5269f250 | Close both now (DB2 dropouts closed) | decision | Harvesta | P requirements\\BACKLOG.md:102 |
| 232 | 11-09 | c73d39a4 | skip the 3 hour tests.. lets consider them 'not needed' and move on | decision | Harvesta | V |
| 233 | 11-10 | c73d39a4 | take the app put it on a new laptop, with new midi controllers and new mixers with different sound cards. And be able to self configure it | ethos | Harvesta | V |
| 234 | 11-10 | c73d39a4 | mimic Tractor... controller editor that's a little bit more integrated into the tool, rather than having a controller editor that's separate | feature | Harvesta | U |
| 235 | 11-10 | c73d39a4 | prompt for the installation of all of the drivers for all of the different types of hardware, including mixers and sound cards | feature | Harvesta | P requirements\\BACKLOG.md:155 |
| 236 | 11-10 | c73d39a4 | this application needs to perform with a simple laptop, so we may need to pick a simple laptop and build to that lowest spec. | constraint | Harvesta | V |
| 237 | 11-10 | c73d39a4 | the old lenovo X1 Yoga... will be my next test device. | decision | Harvesta | V |
| 238 | 11-11 | c73d39a4 | the minipc is unlocked now. and youre free to do whatever you need on it now. | process | Harvesta | V |
| 239 | 11-11 | c73d39a4 | i just setup SSH on the YOGA. | process | Harvesta | V |
| 240 | 11-11 | c73d39a4 | the waveform... traktor colorscheme has more colour depth and fidelity. fidelity is the key here | ui | Harvesta | P requirements\\BACKLOG.md:110 |
| 241 | 11-11 | c73d39a4 | both trakto and harvest have the same issue where the waveform becomes fuzzy or blurry during motion. | bug | Harvesta | U |
| 242 | 11-11 | c73d39a4 | the track warning (red flashing) is much faster than traktors and is much brighter. so this needs work. | bug | Harvesta | V |
| 243 | 11-11 | c73d39a4 | the deck zoom buttons that appear are not in the right orientation / placement | bug | Harvesta | P requirements\\BACKLOG.md:146 |
| 244 | 11-11 | c73d39a4 | file drag and drop from windows explorer doesnt work. ask me questions... potential to make for a messy music library folder. | bug | Harvesta | V |
| 245 | 11-12 | c73d39a4 | the stems decks dont seeme to work | bug | Harvesta | V |
| 246 | 11-12 | c73d39a4 | Yes, like Traktor | decision | Harvesta | V |
| 247 | 11-12 | c73d39a4 | recorder works fine.. but volume on recorded playback is low | bug | Harvesta | V |
| 248 | 11-12 | c73d39a4 | loading to deck> load as stem: selection is greyed out. "remix decks can be tempo master" greyed out. all 'remix desks' options are greyed o | bug | Harvesta | V |
| 249 | 11-12 | c73d39a4 | under global settings > Power add some options for DJ mode power and configuration plan, ask questions to design this. | feature | Harvesta | V |
| 250 | 11-12 | c73d39a4 | "streaming" is unfished / not the same. "broadcasting" is greyed out/ unfished | bug | Harvesta | V |
| 251 | 11-12 | c73d39a4 | "music key" is missing options?! | bug | Harvesta | V |
| 252 | 11-12 | c73d39a4 | does the "harvesta" config page/menu duplicate things on the 'audio setup' page or other pages. can this be incorporated better. | ui | Harvesta | V |
| 253 | 11-12 | c73d39a4 | the contoller manager section needs another look... its very different to the traktor version. | ui | Harvesta | V |
| 254 | 11-12 | c73d39a4 | Mini pc unattended. Go | process | Harvesta | P requirements\\BACKLOG.md:83 |
| 255 | 11-12 | c73d39a4 | I want to move testing and validation over the YOGA. | decision | Harvesta | V |
| 256 | 11-12 | c73d39a4 | the app went white and froze completely (dragging song into stem deck) | bug | Harvesta | V |
| 257 | 11-12 | c73d39a4 | no dont copy traktor across. | constraint | Harvesta | P requirements\\BACKLOG-v2.md:102 |
| 258 | 11-12 | c73d39a4 | the .exe file wont load or install the app | bug | Harvesta | V |
| 259 | 11-12 | c73d39a4 | for the installation, when a system check occurs... it should be agnostic in checking/ validating general / any hardware. | feature | Harvesta | V |
| 260 | 11-12 | c73d39a4 | the DB2 and ASIO is not connecting. i get a red banner (on Yoga) | bug | Harvesta | P requirements\\BACKLOG.md:93 |
| 261 | 11-12 | c73d39a4 | how do i turn the phase meter off in settings ? | feature | Harvesta | P requirements\\BACKLOG.md:238 |
| 262 | 11-12 | c73d39a4 | when i installed the X1 driver it automatically installed the controller manager. | process | Harvesta | P requirements\\BACKLOG-v2.md:102 |
| 263 | 11-12 | c73d39a4 | carbon is a backup now. all testing to be performed on the YOGA (by me, you and dev). | decision | Harvesta | V |
| 264 | 11-12 | c73d39a4 | lets update the yoga with the lastest drivers and necessary software. | process | Harvesta | P requirements\\ROADMAP.md:389 |
| 265 | 11-12 | c73d39a4 | what happened to auto updates ? | bug | Harvesta | P requirements\\BACKLOG.md:102 |
| 266 | 11-12 | c73d39a4 | Stems v1.1 (OpenVINO, the runtime fix, the new stem ideas). 1. The new auto-gain. 2. Any rig, with the hub/dock wording. 3. DJ power mode. 4 | feature | Harvesta | P requirements\\BACKLOG.md:86 |
| 267 | 11-12 | c73d39a4 | Effects; Ozone Maximizer: finish its settings page and match its sound; Stems: NI's stem file format and per-stem FX send; Pattern Player, R | feature | Harvesta | V |
| 268 | 11-12 | c73d39a4 | can we make the master deck change from 'master' to 'sync' when i hit the syn button. this should also transfer the bpm and master to the 'm | feature | Harvesta | V |
| 269 | 11-12 | c73d39a4 | push remix decks to the back of the queue. | decision | Harvesta | V |
| 270 | 11-12 | c73d39a4 | Can you perform any of the checks and tests yourself. Pass testing to TEST chat. | process | Harvesta | P requirements\\BACKLOG.md:156 |
| 271 | 11-12 | c73d39a4 | how complete is the install (Ozone Maximizer) into harvesta ? whats the performance of our installation | feature | Harvesta | P requirements\\BACKLOG.md:90 |
| 272 | 11-13 | c73d39a4 | I want to start looking at pulling requirements from user comments. Can we parse them for good ideas. One is adding support for pioneer hard | feature | Harvesta | P requirements\\BACKLOG.md:229 |
| 273 | 11-13 | c73d39a4 | If it's simple, put it in V1. If it's complicated, put it in V2. (Pioneer support) | decision | Harvesta | V |
| 274 | 11-13 | c73d39a4 | Why would I keep the decompiled code if what we can produce is going to be superior anyway? So the question is our method better or not? | decision | Harvesta | U |
| 275 | 11-13 | c73d39a4 | Is there any way to do the test, the 11 PM test tonight without me? I don't really like testing. | process | Harvesta | P requirements\\BACKLOG.md:156 |
| 276 | 11-13 | a2c5a833 | If you've made any edits to version 1 software, make sure you commit them. | process | Harvesta | P requirements\\BACKLOG.md:194 |
| 277 | 11-13 | c73d39a4 | Dont work on v2, until I tell you to. Until v1 is finished. | process | Harvesta | V |
| 278 | 11-13 | a2c5a833 | bring the 11pm testing forward. do it now. | process | Harvesta | U |
| 279 | 11-13 | c73d39a4 | Is the Numark Mixtrack pro fx. Set to be apart of v1 ? | feature | Harvesta | P requirements\\ROADMAP.md:277 |
| 280 | 11-13 | c73d39a4 | we need to move much faster to v1 completion. | process | Harvesta | P requirements\\BACKLOG.md:102 |
| 281 | 11-13 | c73d39a4 | Proceed with the cut down version. And you have 1 day. | decision | Harvesta | V |
| 282 | 11-13 | c73d39a4 | im not doing a 3 hour mix. thats absurd. | constraint | Harvesta | V |
| 283 | 11-13 | c73d39a4 | can we attempt a mapping for the numark ? | feature | Harvesta | V |
| 284 | 11-13 | c73d39a4 | Finished build is V1 only once done with backlog, to reach parity including all added items. | decision | Harvesta | V |
| 285 | 11-13 | c73d39a4 | leave the DB2 driver build aside for now. move it out of v1. | decision | Harvesta | V |
| 286 | 11-13 | c73d39a4 | is this an important peice of work ? or is it required. if not , cancel it. | process | Harvesta | U |
| 287 | 11-13 | c73d39a4 | 'Packaging' chat... you will prioritise v1 until its complete. but v2.0 REQs will issue you new work | process | Harvesta | V |
| 288 | 11-13 | c73d39a4 | you can reissue DEV and TES chats as attached chats to this packaging chat. | process | Harvesta | P requirements\\BACKLOG-v3.md:25 |
| 289 | 11-13 | c73d39a4 | you are in control of minipc, yoga and carbon laptops for dev and test. | process | Harvesta | V |
| 290 | 11-13 | c73d39a4 | permissions to start new subagents for research, keep them token frugal. | process/ethos | Harvesta | V |
| 291 | 11-13 | c73d39a4 | you can run 3 developers. and test as you need. ensure you keep the laptops awake | process | Harvesta | V |
| 292 | 11-13 | c73d39a4 | i wont have my hands on it for testing. we will have to do our best without the hardware | constraint | Harvesta | V |
| 293 | 11-15 | c73d39a4 | right-click on a particular song and convert it to stems, which didn't work... stream deck, set up as a stem deck, just played it as a regul | bug | Harvesta | V |
| 294 | 11-15 | c73d39a4 | when I set a queue, it doesn't queue to the beat grid. It doesn't snap the queue to the beat grid | bug | Harvesta | V |
| 295 | 11-15 | c73d39a4 | when I set a loop, it starts the loop partway through the beat, so after the beat grid line marker (sync mode) | bug | Harvesta | V |
| 296 | 11-15 | c73d39a4 | doesn't let me snap to the start of the beat grid when I jump beat back or jump the beat forward | bug | Harvesta | V |
| 297 | 11-15 | c73d39a4 | Make sure that you've got a good plan for agent token usage... We shouldn't really be going for the higher agents when we just need the lowe | process/ethos | Harvesta | U |
| 298 | 11-15 | d73e73e1 | this chat is for everything AFTER we reach the V1.0 milestone. ie. new skins. and enhancements to harvesta only. | process | Harvesta | P requirements\\BACKLOG.md:102 |
| 299 | 11-15 | 69393020 | It needs to be one DJ software package called Harvester, and it will go through its own development lifecycle, version 1, 2, 3 and more. | decision | Harvesta | V |
| 300 | 11-15 | 69393020 | leaving Harvester in its own GitHub repository. | decision | Harvesta | V |
| 301 | 11-15 | a2c5a833 | add the second developer | process | Harvesta | V |
| 302 | 11-15 | 69393020 | I don't want to stop work or to remove code... Leave the repository as it is and leave the code development as it is. | constraint | Harvesta | V |
| 303 | 11-15 | d73e73e1 | one repository, one development process for Harvester, where the same chat drives out version 1, 1.1, 1.2, then on to version 2 and version  | decision | Harvesta | V |
| 304 | 11-15 | d73e73e1 | Harvester version 1 will [keep] gaining features... until version 2 is on the development bench, which will then close version 1 | decision | Harvesta | P requirements\\BACKLOG.md:169 |
| 305 | 11-15 | a2c5a833 | fixes after the Harvester version 1 will be managed in the Harvester 1 requirements chat | process | Harvesta | V |
| 306 | 11-15 | a2c5a833 | I want backlog V1 backlog ownership managed by the V1 requirements chat. | process | Harvesta | V |
| 307 | 11-15 | d73e73e1 | consider it a feature to add as an element (playing mode) of harvesta v1.1. (nfc-mixxx-loader) you must ask me questions | feature | Harvesta | P requirements\\BACKLOG.md:179 |
| 308 | 11-15 | d73e73e1 | vinyl style way of DJing, giving you vinyl feel, and also something for guests to play at a party. It gives you a visual of the vinyl | product-idea | Harvesta | V |
| 309 | 11-15 | d73e73e1 | physical round discs with the NFC chip... place the NFC on a card reader, and then that will trigger the songs to play in the vinyl view | feature | Harvesta | V |
| 310 | 11-15 | d73e73e1 | flag if it's enabled or not, so that we can turn this feature on or not | ui | Harvesta | P requirements\\BACKLOG.md:243 |
| 311 | 11-15 | d73e73e1 | card points to... exact file, with the fallback being artist and title | feature | Harvesta | P requirements\\BACKLOG.md:179 |
| 312 | 11-15 | d73e73e1 | It'll have to be an unplaying deck... when tapping the card it needs to know which side | feature | Harvesta | U |
| 313 | 11-15 | d73e73e1 | this is played with a controller that has a platter. eg numark. one reader. we can add an NFC reader (peripheral) | feature | Harvesta | V |
| 314 | 11-15 | d73e73e1 | guests (anyone) can dj themselves. but a switch on the mode to allow both. | feature | Harvesta | V |
| 315 | 11-15 | d73e73e1 | preference is for internal mixer, for maximum DJ mixer visuals | ui | Harvesta | V |
| 316 | 11-15 | d73e73e1 | keep my brothers decisions and options... mimic vinyl DJing as it would have been in yr 2000. | ethos | Harvesta | V |
| 317 | 11-15 | d73e73e1 | pick a quintessential DJ mixer of the time, but yes you can leave the logos out. | ui | Harvesta | P requirements\\BACKLOG.md:179 |
| 318 | 11-15 | d73e73e1 | browser to be hidden, instead the user can choose to use NFC physical discs, or display a crate of records to choose from (based on a playli | ui | Harvesta | P requirements\\BACKLOG.md:179 |
| 319 | 11-15 | a2c5a833 | Can we make an amalgam of what is really good from Tractor and the things that we do better? | ethos | Harvesta | V |
| 320 | 11-15 | a2c5a833 | I'm not personally testing every single item. ...overnight test... pick a couple of items and close the rest | process | Harvesta | V |
| 321 | 11-15 | a2c5a833 | Why is it taking 7 to 8 hours? ... Can we speed any of this up? | process | Harvesta | P requirements\\BACKLOG.md:102 |
| 322 | 11-15 | a2c5a833 | Vestax visual design is my choice. But in gold if its available. | ui | Harvesta | V |
| 323 | 11-15 | a2c5a833 | cut the controls back. Drop 'PGM1 and PGM2 isolators', mic and line 4, effects. | ui | Harvesta | V |
| 324 | 11-15 | a2c5a833 | Yes, add the 1200s. (Technics turntables for vinyl mode) | feature | Harvesta | P requirements\\BACKLOG.md:179 |
| 325 | 11-15 | a2c5a833 | It looks absolutely atrocious. I want a 1 to 1 visual replica. | ui | Harvesta | V |
| 326 | 11-15 | a2c5a833 | replace what was there with "Harvesta" brand and 'Vinyl Mode' for sub line.. using the vestax font and colour for the mixer and technics fon | ui | Harvesta | V |
| 327 | 11-15 | a2c5a833 | turntable logos are ok, just need the colours to be muted and carry the texture of the felt slip mat. | ui | Harvesta | P requirements\\BACKLOG.md:179 |
| 328 | 11-15 | a2c5a833 | mixer logo needs work. wordmark is too large and red is too bright. also need to introduce harvesta logo. | ui | Harvesta | P requirements\\BACKLOG.md:179 |
| 329 | 11-15 | a2c5a833 | the Numark Mixtrack Pro FX is on delivery. | other | Harvesta | V |
| 330 | 11-15 | a2c5a833 | I won't have Pioneer equipment to test with. | constraint | Harvesta | V |
| 331 | 11-15 | a2c5a833 | first 1.1 list will be drawn up... I don't want to work on it until after version 1 ships completely. | process | Harvesta | V |
| 332 | 11-15 | a2c5a833 | we need to do some test plugins for the plugin experiment | feature | Harvesta | P requirements\\BACKLOG-v2.md:102 |
| 333 | 11-15 | a2c5a833 | we will get to a point where we need to stop incorporating my brothers choices and input, and refer to them as inspiration. | constraint | Harvesta | V |
| 334 | 11-15 | a2c5a833 | After 1.22.0 | constraint | Harvesta | V |
| 335 | 11-15 | a2c5a833 | vinyl mode: 3 visual skins and 2 modes. Skin 1 designed tonight; Skin 2 turntable and mixer in Harvesta design language; Skin 3 vinyl only | feature | Harvesta | P requirements\\BACKLOG.md:179 |
| 336 | 11-15 | a2c5a833 | (mode 1) vinyl DJ mode (mode 2) vinyl DJ mode playing as jukebox (auto) | feature | Harvesta | V |
| 337 | 11-15 | a2c5a833 | keep it for after v1. use the spare developers to work on v1 work. | decision | Harvesta | V |
| 338 | 11-15 | a2c5a833 | if we have spare capacity tonight we should start working on other things. Eg V1.1 and v2 backlogs. | process | Harvesta | V |
| 339 | 11-15 | a2c5a833 | Use default traktor pro 4 default value for mixer filters. Restart waveform come trace. | decision | Harvesta | V |
| 340 | 11-15 | a2c5a833 | Download keyfinder. I dont have a .pak / Build s test pak / Add it in | feature | Harvesta | P requirements\\BACKLOG.md:151 |
| 341 | 11-15 | a2c5a833 | for sondela same. perhaps longer transients in 'current' and inkondo-drums are the same. (stem test feedback) | bug | Harvesta | V |
| 342 | 11-15 | a2c5a833 | both vinyl mode previews require alot of work before theyre used. | ui | Harvesta | V |
| 343 | 11-15 | a2c5a833 | V1 as a time sensitive priority then moving to v1.1 and v2. | process | Harvesta | P requirements\\BACKLOG.md:102 |
| 344 | 11-15 | a2c5a833 | skin 3: records run off the edge of the screen; 2x2 pixel dots | ui | Harvesta | V |
| 345 | 11-15 | a2c5a833 | for skin 1 remove (trim) the surrounding background, its empty space. | ui | Harvesta | V |
| 346 | 11-15 | a2c5a833 | HV-022 and HV-031 both pass. | process | Harvesta | V |
| 347 | 11-15 | a2c5a833 | skin 3 2 deck mode. move the centre of the record to align with top left quadrant, yet still showing the white record centre | ui | Harvesta | V |
| 348 | 11-15 | a2c5a833 | the yellow needs work.. both shape design and placement. level meter is too tall, perhaps vertical and much smaller on the bottom right | ui | Harvesta | V |
| 349 | 11-15 | a2c5a833 | two-tone needle. but i may change it up later | ui | Harvesta | V |
| 350 | 11-16 | a2c5a833 | settings page in 'preference' a couple of choices and colours for the needle, which includes orientation (vertical, horizontal, inline with  | feature | Harvesta | V |
| 351 | 11-16 | a2c5a833 | HV-079. loop recorder... doesnt line up with sync, it keeps recording over the previous 4 bars, i should only be recording the last 4 bars | bug | Harvesta | V |
| 352 | 11-16 | a2c5a833 | HV-084. loading songs in stem decks seems slow(ish)... stem preparation also slow | bug | Harvesta | P requirements\\BACKLOG.md:154 |
| 353 | 11-16 | a2c5a833 | songs going through stem processing show up in the 'preparation' list in the browser | feature | Harvesta | V |
| 354 | 11-16 | a2c5a833 | any song needing preparation (not analysed, or missing meta data, tags) would need to be listed in the preparation list. multiple stem songs | feature | Harvesta | V |
| 355 | 11-16 | a2c5a833 | a small browser window next to the loop recorder for previously recorded loops. DJ may want to bring them back. | feature | Harvesta | V |
| 356 | 11-16 | a2c5a833 | HV-012 where is the playlist. can you load it on the yoga. | process | Harvesta | P requirements\\BACKLOG-v2.md:149 |
| 357 | 11-16 | a2c5a833 | hv-012: samphete, drifteando, deeper thought, just livin, comin 2 get you. grids are not aligned or not in sync with the tick. | bug | Harvesta | V |
| 358 | 11-16 | a2c5a833 | what is beat tick ? define | other | Harvesta | P requirements\\ARCHITECTURE-platform.md:234 |
| 359 | 11-16 | a2c5a833 | tested Skin1 and some of the record playing elements are missing. pulling the record back. gentle start / stop. | bug | Harvesta | V |
| 360 | 11-16 | a2c5a833 | click and drag to pick up the needle and release to drop on the record. | feature | Harvesta | V |
| 361 | 11-16 | a2c5a833 | the mixer dials arent marked properly.. also turning them moves the markings along with it. | bug | Harvesta | V |
| 362 | 11-16 | a2c5a833 | vinyl mode is getting better, but the UI is still so clunky.. any tools out there in the world that could help | ui | Harvesta | U |
| 363 | 11-16 | a2c5a833 | start putting releases on github. id like to build a strategy for that. | process | Harvesta | P requirements\\BACKLOG.md:251 |
| 364 | 11-16 | a2c5a833 | GitHub's free plan? How much space... file sizes... will our plan work | constraint | Harvesta | P requirements\\BACKLOG.md:90 |
| 365 | 11-16 | a2c5a833 | As we push major releases, we should drop interim releases. I don't particularly want tranches of repos. | decision | Harvesta | V |
| 366 | 11-16 | a2c5a833 | version 2 and version 3 on the free plan. I don't want to buy... keep the documentation simple too. | constraint | Harvesta | V |
| 367 | 11-16 | a2c5a833 | Proceed. Your arguments are sound. (GitHub release plan) | decision | Harvesta | P requirements\\BACKLOG.md:151 |
| 368 | 11-16 | a2c5a833 | write-up that describes what's going on... put detail and description onto that page | feature | Harvesta | P requirements\\BACKLOG.md:215 |
| 369 | 11-16 | a2c5a833 | reference Pioneer record box page and Native Instruments Traktor page... same language tone, using the same phrases | ethos | Harvesta | U |
| 370 | 11-16 | a2c5a833 | drop vinyl mode from the description; table of all features (3 columns): beyond Traktor, from Mixxx/Pioneer/Rekordbox/Serato, AI, scripting, | feature | Harvesta | U |
| 371 | 11-16 | a2c5a833 | mark everything that is not yet built with the flag... then publish | process | Harvesta | V |
| 372 | 11-16 | a2c5a833 | Put the latest RC up. note at the top saying we are working through release candidates until we can get a good V1.0 out the door. | process | Harvesta | P requirements\\BACKLOG.md:215 |
| 373 | 11-16 | a2c5a833 | a button right next to Sync and Master called Stem. When I press that, it toggles the deck to a Stem deck and back again. | feature | Harvesta | V |
| 374 | 11-16 | a2c5a833 | Put it in 1.0 | decision | Harvesta | V |
| 375 | 11-16 | a2c5a833 | loop recorder showed big issues. i recorded my notes in the MD file. | bug | Harvesta | P requirements\\BACKLOG.md:149 |
| 376 | 11-16 | a2c5a833 | Traktor... can pick up drifting tempo and correct the grid as the song progresses? | feature | Harvesta | P requirements\\BACKLOG.md:240 |
| 377 | 11-16 | a2c5a833 | deep dive into Rekordbox dynamic analysis mode and the grid that follows the song... plan it for version 1.2 | feature | Harvesta | V |
| 378 | 11-16 | a2c5a833 | Drifting track follows the master. The master does not follow the drifting track. | feature | Harvesta | V |
| 379 | 11-16 | a2c5a833 | I don't want it representing a sliding tempo in the middle of my mix. | ethos | Harvesta | U |
| 380 | 11-16 | a2c5a833 | wait for 61 to update GitHub. | process | Harvesta | V |
| 381 | 11-16 | a2c5a833 | Ill expedite keyfinder. it should be cleared by tomorrow. | constraint | Harvesta | V |
| 382 | 11-16 | a2c5a833 | mixer EQs... 'EQ type' under preferences... add frequency filters/isolators that I use in the DB2 (high-pass, low-pass, resonance), after v1 | feature | Harvesta | P requirements\\BACKLOG.md:195 |
| 383 | 11-16 | a2c5a833 | it would be good to choose the mode for each channel separately | feature | Harvesta | V |
| 384 | 11-16 | a2c5a833 | vinyl mode figma design... this is the design for 'skin3'; play position and needle marker; grab and scratch | feature | Harvesta | P requirements\\BACKLOG.md:179 |
| 385 | 11-16 | a2c5a833 | on all the laptops. a black 'cmd' window constantly appears and wont close down. | bug | Harvesta | U |
| 386 | 11-16 | a2c5a833 | one exception, on the laptops you can pause lenovo apps during gig mode | constraint | Harvesta | V |
| 387 | 11-16 | a2c5a833 | make sure the decks start as regular decks and STEM button is turned off by default. | feature | Harvesta | V |
| 388 | 11-16 | e13b35e0 | what are we missing... blind spot... ideas for better performance as a DJ, preparation for the gig and practicing | product-idea | Harvesta | V |
| 389 | 11-16 | a2c5a833 | you (and the tester chat) plans out better / more tests of the product, i dont have a lot of time to put towards testing | process | Harvesta | V |
| 390 | 11-16 | a2c5a833 | DB faders (levels) and EQs are fully open. and trim is set to not clip the master. basis for all practice, gigs and tests. | constraint | Harvesta | V |
| 391 | 11-16 | a2c5a833 | keep it simple. only introduce the recommendation IF there is reasonable crash data to support the need | ethos | Harvesta | V |
| 392 | 11-16 | a2c5a833 | Xone DB2 has EQ filters (LP,MF,HP) and the sound is unfiltered. | constraint | Harvesta | V |
| 393 | 11-16 | a2c5a833 | let Harvesta-test check (b) first, and fall back to (a) only if Windows doesn't have it | process | Harvesta | V |
| 394 | 11-16 | a2c5a833 | make sure that all the features from 'feature review' chat are validated before going ahead. most of them are junk. | process | Harvesta | V |
| 395 | 11-16 | a2c5a833 | keep this 'Grid and key suspect queue with fast review' | feature | Harvesta | V |
| 396 | 11-16 | a2c5a833 | drop the 'handover mode' and drop the gig day audio chain. | decision | Harvesta | V |
| 397 | 11-16 | a2c5a833 | keep 1, 4, 8, 10, 14, 15, 16, 25, 26, the rest can be dropped. keep 19 and 20. | decision | Harvesta | V |
| 398 | 11-16 | a2c5a833 | i see your argument now for DB2 midi capture. but ... configure the DB2 EQ filters exactly so they sound the same. | feature | Harvesta | V |
| 399 | 11-16 | a2c5a833 | load of stem separation... high quality audio, highly efficient and really elegant tool. once you find the tool that works better, lets REA  | ethos | Harvesta | P requirements\\BACKLOG.md:154 |
| 400 | 11-16 | a2c5a833 | processor planning and distributing processing across GPU... testing the SCNET model... compression and any other tricks | feature | Harvesta | P requirements\\BACKLOG.md:213 |
| 401 | 11-16 | e13b35e0 | the phone app is also a feature... a second control unit for harvesta and the other apps. | product-idea | Harvesta | P requirements\\BACKLOG-v2.md:102 |
| 402 | 11-16 | e13b35e0 | I'd like a good quality file first to produce a stem from, and then... saved as good quality thereafter | ethos | Harvesta | V |
| 403 | 11-16 | e13b35e0 | my decision is to keep 16-bit FLAC as the stem format | decision | Harvesta | V |
| 404 | 11-16 | e13b35e0 | setting to the stem preferences page where the user can select file format for stems; quick low-quality stem, later background high-fidelity | feature | Harvesta | P requirements\\BACKLOG.md:216 |
| 405 | 11-16 | e13b35e0 | The only way a user should be able to create a stem is by actively requesting the song to be made to stem, or a list of songs. | constraint | Harvesta | V |
| 406 | 11-16 | e13b35e0 | notification saying how much disk space is being used by stems | feature | Harvesta | V |
| 407 | 11-16 | a2c5a833 | All decks should be defaulted to playing a regular audio file. only when a stem deck is live... file asked to be a stem | decision | Harvesta | V |
| 408 | 11-16 | a2c5a833 | settings should be off by default, and a warning banner "selecting this will take your X gigabyte library to be X gigabytes in stem files" | ui | Harvesta | V |
| 409 | 11-16 | a2c5a833 | Heavy whole library jobs... aggressive CPU, long processing time, aggressive disk space. anything that impacts the user during playback or s | constraint | Harvesta | P requirements\\BACKLOG-v2.md:33 |
| 410 | 11-16 | a2c5a833 | I'm not particularly too sure what the dry wet knob actually does... explain (loop recorder) | bug | Harvesta | P requirements\\BACKLOG.md:239 |
| 411 | 11-16 | a2c5a833 | the audio was a little quieter on the loop recorder than the main mix | bug | Harvesta | P requirements\\BACKLOG.md:149 |
| 412 | 11-16 | a2c5a833 | when I record a loop, it's not in sync with the main track | bug | Harvesta | V |
| 413 | 11-16 | a2c5a833 | I prefer that the loop locks to the deck it was recorded from. | feature | Harvesta | V |
| 414 | 11-16 | a2c5a833 | can we bring the final build up to today ? | process | Harvesta | V |
| 415 | 11-16 | a2c5a833 | nobody else has the same hardware (DB2 or X1s) so V1 should remove reference for those device setups... visually as agnostic as possible | ui | Harvesta | V |
| 416 | 11-16 | a2c5a833 | yep, change github now. | process | Harvesta | V |
| 417 | 11-16 | a2c5a833 | seamless first install, guide asking where music files are, previous tools, hardware, sound cards, mixers... controller mappings. this must  | feature | Harvesta | P requirements\\BACKLOG.md:220 |
| 418 | 11-16 | a2c5a833 | installer should be short, and the guide to configure... must run on first start | decision | Harvesta | V |
| 419 | 11-16 | a2c5a833 | import from: Traktor is a good place to start... Rekordbox, Serato, Mixxx later; iTunes not interested | feature | Harvesta | P requirements\\BACKLOG.md:220 |
| 420 | 11-16 | a2c5a833 | DJ power mode in the guide... describe it, offer it... a couple of settings: off, mild, full, aggressive | feature | Harvesta | P requirements\\BACKLOG.md:220 |
| 421 | 11-16 | a2c5a833 | yoga is online now.. you can bring testing forward. | process | Harvesta | P requirements\\BACKLOG-v2.md:112 |
| 422 | 11-16 | a2c5a833 | start prepping for v1.0.1 | process | Harvesta | U |
| 423 | 11-17 | a2c5a833 | why 3 decks only? whats the limitation? | feature | Harvesta | P requirements\\BACKLOG.md:154 |
| 424 | 11-17 | a2c5a833 | most of these functions controllable and managed in the settings in preferences | ui | Harvesta | V |
| 425 | 11-17 | a2c5a833 | new feature request. Looper / sequencer as a deck. | feature | Harvesta | P requirements\\BACKLOG.md:227 |
| 426 | 11-17 | a2c5a833 | phase 1 in 1.1 is the same tool just in a deck. phase 2 is fully realised looper and or sequencer. keep alongside. | decision | Harvesta | V |
| 427 | 11-17 | a2c5a833 | status of the drum pattern sequencer? thought it was supposed to be part of Traktor Pro 4 | feature | Harvesta | P requirements\\BACKLOG-v2.md:128 |
| 428 | 11-17 | a2c5a833 | HV 157... Looper... record audio and play it, loop in entirety or chopping up via a performance pad | feature | Harvesta | P requirements\\BACKLOG.md:228 |
| 429 | 11-17 | a2c5a833 | pattern player and drum kit either performance pad stabs or sequenced like an 808... different types of decks that we can load | feature | Harvesta | V |
| 430 | 11-17 | a2c5a833 | What's the problem with raising the limit to 2 gigabytes? | constraint | Harvesta | U |
| 431 | 11-17 | a2c5a833 | notification... stem deck uses space... RAM recommended to play 4 decks with stem. Otherwise it'll work with less | ui | Harvesta | V |
| 432 | 11-17 | a2c5a833 | primary goal is to make this as lean as possible so that you can get the highest fidelity audio with all 4 decks playing stem on the leanest | ethos | Harvesta | V |
| 433 | 11-17 | a2c5a833 | My decision is A, ship now. | decision | Harvesta | V |
| 434 | 11-17 | a2c5a833 | Traktor has broadcast. Broadcast should send a stream to a server (hosted internally or not) this needs a deep dive | feature | Harvesta | V |
| 435 | 11-17 | a2c5a833 | final master output to a variety of outputs: PA system, streaming services, broadcasts and radio, recording devices (DAC) | feature | Harvesta | V |
| 436 | 11-17 | a2c5a833 | save comments in the .md file. | process | Harvesta | P requirements\\BACKLOG-v2.md:75 |
| 437 | 11-17 | a2c5a833 | installer and the guide are a bit average looking. and very text heavy. | ui | Harvesta | V |
| 438 | 11-17 | a2c5a833 | MWBlite fixing the installer, visually... use the harvest colour scheme... placement, spacing and design elements are the way to go | ui | Harvesta | V |
| 439 | 11-17 | a2c5a833 | when beat skipping via 'beat' X1 button, id prefer to jump the beat grid lines | feature | Harvesta | V |
| 440 | 11-17 | a2c5a833 | ship without the licence tick, check page is fine | decision | Harvesta | V |
| 441 | 11-17 | a2c5a833 | loading new track while stopped... dead air before first beat... I want to jump to that beat, it always jumps 4 beats and straight past | bug | Harvesta | V |
| 442 | 11-17 | a2c5a833 | 1.0.2, and yes to the shift 1-beat jump | decision | Harvesta | V |
| 443 | 11-17 | a2c5a833 | Every fourth hit of the cue button on beat didnt work. | bug | Harvesta | V |
| 444 | 11-17 | a2c5a833 | lagging cue press issue (sync mode, X1s)... hit multiple cue stabs without problems... land on a beat, half, quarter, eighth beat | bug | Harvesta | P requirements\\BACKLOG.md:239 |
| 445 | 11-17 | a2c5a833 | March traktor. No sound. (cue/stab design answers) | decision | Harvesta | P requirements\\BACKLOG.md:229 |
| 446 | 11-17 | e13b35e0 | phone app connect to your DJ setup... preload songs into an agreed playlist... request list... phone shows title of songs on all decks | feature | Harvesta | P requirements\\ROADMAP.md:222 |
| 447 | 11-17 | e13b35e0 | Guest controls can be configured and should be configurable... poll the dance floor, likes on a song | feature | Harvesta | P requirements\\BACKLOG.md:241 |
| 448 | 11-17 | e13b35e0 | guests don't see the paths and metadata of the files. They only see titles, artist, some key info | constraint | Harvesta | P requirements\\ROADMAP.md:222 |
| 449 | 11-17 | e13b35e0 | Guests can and sometimes should be able to see the rest of the library... another tab | feature | Harvesta | V |
| 450 | 11-17 | e13b35e0 | small built-in server on Harvester would attribute all of these functions | decision | Harvesta | V |
| 451 | 11-17 | e13b35e0 | Wi-Fi/network is outside this project, not a part of the project | constraint | Harvesta | P requirements\\BACKLOG-v3.md:47 |
| 452 | 11-17 | a2c5a833 | cue stab: vocal doesn't have to line up exactly... percussion cue needs to play on beat, then stretch/slide quickly onto beat | feature | Harvesta | P requirements\\ROADMAP.md:216 |
| 453 | 11-17 | a2c5a833 | stabs and the queuing work to be done in 1.02. study behavior across all of the DJ tools | decision | Harvesta | V |
| 454 | 11-17 | a2c5a833 | tighten the tolerances... or just let it play synced, whole cue sample, an eighth of a beat off | decision | Harvesta | V |
| 455 | 11-17 | a2c5a833 | I do play a lot of loops, so queuing over a loop needs to be resolved regardless | bug | Harvesta | V |
| 456 | 11-17 | e13b35e0 | DJ can click and drag it onto a deck, then it starts to analyze as it plays | feature | Harvesta | P requirements\\BACKLOG.md:90 |
| 457 | 11-17 | a2c5a833 | study Traktor: watch it in the yoga research session after RC4 checks, and read code | process | Harvesta | P requirements\\ROADMAP.md:220 |
| 458 | 11-17 | a2c5a833 | pickup: if sound starts less than half a beat early, load on the downbeat and skip the pickup | feature | Harvesta | V |
| 459 | 11-17 | a2c5a833 | Traktor sometimes picks the wrong first cue... resolve and pick up the first beat | feature | Harvesta | P requirements\\BACKLOG.md:240 |
| 460 | 11-17 | a2c5a833 | With snap off, the setting does nothing right now, so the track still loads at the very start, dead air included. | bug | Harvesta | V |
| 461 | 11-17 | a2c5a833 | HV 169 release, put it into 1.2. lengthy intro is something like 30 seconds | decision | Harvesta | V |
| 462 | 11-17 | a2c5a833 | don't auto grid over the top of the stuff that I've done (manual cues) | constraint | Harvesta | V |
| 463 | 11-17 | a2c5a833 | key match: turn key lock on automatically when matching keys; copy the playing deck's fine tuning as whole | feature | Harvesta | V |
| 464 | 11-17 | a2c5a833 | Carbon sessions for Traktor, Serato, Mixxx, Rekordbox... watch Traktor run on the Carbon | process | Harvesta | V |
| 465 | 11-17 | e13b35e0 | guests see what was played earlier, live, and introduce new songs | feature | Harvesta | P requirements\\BACKLOG.md:179 |
| 466 | 11-17 | e13b35e0 | all DJs have phones connected to the laptop, updating playlists and seeing what is playing now | feature | Harvesta | P requirements\\BACKLOG.md:241 |
| 467 | 11-17 | a2c5a833 | library tab on the phone page would be on by default; gig plan needs a built-in template | decision | Harvesta | V |
| 468 | 11-17 | a2c5a833 | Rebuild 1.0.1 | process | Harvesta | V |
| 469 | 11-17 | a2c5a833 | analyze new imported tracks bug: ship tonight, fix in 1.0.2; then "fix it now. Take the time" | bug | Harvesta | V |
| 470 | 11-17 | a2c5a833 | Can we shorten the soak periods? They seem to be ridiculously long. | process | Harvesta | V |
| 471 | 11-17 | a2c5a833 | small fixes 20 to 30 minutes, engine audio/stem/memory tests 60 minutes max, feature releases 1.5 hours. That's the rule. | constraint | Harvesta | P requirements\\ROADMAP.md:229 |
| 472 | 11-17 | a2c5a833 | if I do a 3-hour test, I will do that myself... so don't ask for them | process | Harvesta | V |
| 473 | 11-17 | a2c5a833 | HV-126 recording track list: it has to be what we can actually hear. | feature | Harvesta | V |
| 474 | 11-17 | a2c5a833 | cue stab should be a setting... both 1.0.1-style mode and the Rekordbox performative stab mode (plays instantly from cue; Play snaps to beat | feature | Harvesta | P requirements\\BACKLOG.md:239 |
| 475 | 11-17 | a2c5a833 | default mode should be performative | decision | Harvesta | V |
| 476 | 11-17 | a2c5a833 | stab snap can be removed completely. | decision | Harvesta | V |
| 477 | 11-17 | a2c5a833 | DB2 and mixers that send MIDI: MIDI control identifies live songs; no-MIDI mixers: simple option A; fix-after-set later via Crate | feature | Harvesta | P requirements\\ROADMAP.md:231 |
| 478 | 11-17 | a2c5a833 | special audio-monitoring tool... back burner until someone calls out for it | decision | Harvesta | P requirements\\BACKLOG.md:197 |
| 479 | 11-17 | a2c5a833 | DB2 MIDI track list timing: anytime. Don't rush to put that in. | decision | Harvesta | V |
| 480 | 11-17 | a2c5a833 | cap of 10 minutes for a song, anything above that streams from disk. nobody mixes with a 50-minute long song | constraint | Harvesta | V |
| 481 | 11-17 | a2c5a833 | too many settings in the preferences page now; not sure I want that as a setting | ui | Harvesta | V |
| 482 | 11-17 | a2c5a833 | tidy preferences: switches that open and close sections or panels... drill down without seeing everything at once | ui | Harvesta | V |
| 483 | 11-17 | a2c5a833 | search box with intelligent searching; extend and simplify the Traktor layout; group by task; don't move away from Traktor; 1.1 | ui | Harvesta | P requirements\\BACKLOG.md:243 |
| 484 | 11-17 | a2c5a833 | grayed out placeholders represent functionality... address missing functionality and turn back on, or decide to keep or not | bug | Harvesta | P requirements\\BACKLOG.md:243 |
| 485 | 11-17 | a2c5a833 | I need to understand more about the vocal model choice for stems. What's happened there? | feature | Harvesta | V |
| 486 | 11-17 | a2c5a833 | "I want a full diagnostic review and development process to do some deep research analysis and recommendation before we go ahead" (stems/voc | process/ethos | Harvesta | V |
| 487 | 11-17 | a2c5a833 | "you can download anything you need for the stem analysis work." | decision | Harvesta | V |
| 488 | 11-17 | a2c5a833 | "I'm okay to rebuild my stems, delete them and restart again. It's not a worry." | decision | Harvesta | V |
| 489 | 11-17 | a2c5a833 | "Publish and release 1.0.1" | process | Harvesta | V |
| 490 | 11-17 | a2c5a833 | "not locking it down, making it available so others can edit the raw code... also on the install they can add new features." (modular/script | ethos/feature | Harvesta | V |
| 491 | 11-17 | a2c5a833 | "I don't want to start creating my own skins and my own visuals... My game is to level out a platform" (users make skins/decks/filters/effec | ethos/decision | Harvesta | V |
| 492 | 11-17 | a2c5a833 | "(c) Platform-only 1.3/1.4" | decision | Harvesta | V |
| 493 | 11-17 | a2c5a833 | "Keep all six extras for 1.3" | decision | Harvesta | V |
| 494 | 11-17 | a2c5a833 | "I don't want to spend any money on this feature, but I do want it signed." (package signing, free options e.g. SignPath) | constraint | Harvesta | U |
| 495 | 11-17 | a2c5a833 | "someone new install this app without any modifications to their security features" | constraint | Harvesta | P requirements\\BACKLOG.md:156 |
| 496 | 11-17 | a2c5a833 | "I also don't really want this on the Microsoft Store itself." (files not copied to MS databases) | constraint | Harvesta | P requirements\\BACKLOG.md:102 |
| 497 | 11-17 | a2c5a833 | "Our development cycle is way too fast for us to constantly be pushing stuff to Microsoft's security page." | constraint | Harvesta | U |
| 498 | 11-17 | a2c5a833 | "let's just follow Artcraft's lead... Windows setup installs for the current user by default" | decision | Harvesta | V |
| 499 | 11-17 | a2c5a833 | "admin rights - Yoga as it is, which is what V1+ REQ recommends" | decision | Harvesta | V |
| 500 | 11-17 | a2c5a833 | "while waiting.. run separate tranches, prepare and develop packages in the backlog." (repeats 11-25 "work on something else") | process | Harvesta | P requirements\\BACKLOG.md:241 |
| 501 | 11-17 | a2c5a833 | "Download 'Beat This!'" / "feel free to download what you need" | decision | Harvesta | V |
| 502 | 11-18 | a2c5a833 | "prioritise 2, then 1. in v1.2." (metadata enrichment first) ; "keep 1 to 4, and drop 5, 6, and 7" | decision | Harvesta | V |
| 503 | 11-18 | a2c5a833 | "when is Numark controller config ready for my brother to test harvesta." | feature | Harvesta | P requirements\\BACKLOG.md:153 |
| 504 | 11-18 | a2c5a833 | "I'm going to make a decision now to remove the two skin options... and instead develop an SDK" (vinyl mode skins deleted from pack/installe | decision | Harvesta | V |
| 505 | 11-18 | a2c5a833 | "the only thing that the SDK should do in version 0.1 is to reskin either the complete user interface... or individual decks, and to resize  | feature | Harvesta | V |
| 506 | 11-18 | a2c5a833 | "SDK should become an element on its own that lives on the Harvester page... download the main app or download the SDK." (1.3) | feature | Harvesta | V |
| 507 | 11-18 | a2c5a833 | "keep the skin loader and the NFC code and archive the rest." | decision | Harvesta | V |
| 508 | 11-18 | a2c5a833 | "I want you to get in there and examine the code and look at tractor itself." (not just manual) | process | Harvesta | V |
| 509 | 11-18 | a2c5a833 | "Labeling, you don't have to process all of the songs, just pick a subset" | process | Harvesta | V |
| 510 | 11-18 | a2c5a833 | "We have some spare processing ability. What other things can we plan, develop and test?" | process | Harvesta | P requirements\\BACKLOG.md:194 |
| 511 | 11-18 | a2c5a833 | "I want to put him in charge... of developing vinyl mode through the SDK as a skin... he should tell me that, not the other way around. We s | ethos/decision | Harvesta | V |
| 512 | 11-18 | c73d39a4 | "set up an agent... one key job is to validate the packages before pushing them to GitHub... only agent that can do it" (Release Gate; label | process | Harvesta | P requirements\\BACKLOG.md:251 |
| 513 | 11-18 | a2c5a833 | "why isnt the stem model packages in with the latest release?" / "restore the stem model" | bug | Harvesta | P requirements\\BACKLOG.md:77 |
| 514 | 11-18 | a2c5a833 | "finish all the 'XS' and 'S' jobs" (size XS-XL estimates requested) | process | Harvesta | P requirements\\BACKLOG.md:90 |
| 515 | 11-18 | a2c5a833 | "/BTW why are there multiple files. ..EXEs in github?" ; "easy to use and understand, for the user to download a single file perhaps? Otherw | ui/process | Harvesta | V |
| 516 | 11-19 | a2c5a833 | "Installer restyle. 'HARVESTA' when used as a logo should be just helvetica light in capital letters.. That's the only change" | ui | Harvesta | V |
| 517 | 11-20 | a2c5a833 | "i dont plan to go back to historic versions of any releases.. but i do think we should keep major release in the repo" | decision | Harvesta | V |
| 518 | 11-20 | a2c5a833 | "was izotope photon considered?" ; Photon "is a stem tool. its installed. you can also read the page." | process | Harvesta | P requirements\\BACKLOG-v2.md:128 |
| 519 | 11-20 | a2c5a833 | "our original open agreement carries over for this project" (Boris FX/iZotope product mgmt allows use) | constraint | Harvesta | P requirements\\ROADMAP.md:305 |
| 520 | 11-22 | aac93272 | "I want the mechanics that makes Photon run the models... and I want a copy of the model in Harvester." (REA of Photon) | feature | Harvesta | P requirements\\BACKLOG.md:151 |
| 521 | 11-22 | aac93272 | "the stems that we've produced live aren't that great. Also, when I loop the stem and cut between drums and vocals and bass, sometimes it fr | bug | Harvesta | P requirements\\BACKLOG.md:262 |
| 522 | 11-22 | aac93272 | "Am I the master or are you?" (rejects refusal re iZotope encryption; vendor confirmed use) | ethos | Harvesta | U |
| 523 | 11-22 | aac93272 | "can we use the photon engine or the model? because if we cant actually use either of them then why are we testing them" | process | Harvesta | P requirements\\BACKLOG.md:250 |
| 524 | 11-22 | e13b35e0 | "ingest, analyse, validate then recommend" StemWave-Extract / ScratchWave; "add the waveforms as options in harvesta" | product-idea | Harvesta | U |
| 525 | 11-22 | e13b35e0 | "allowing the different engines in 'configuration' would be great." (stem engine choice) | feature | Harvesta | P requirements\\BACKLOG.md:216 |
| 526 | 11-22 | e13b35e0 | "Bench StemgenRT on the mini PC under the standing stems-analysis download OK? yes." | decision | Harvesta | P requirements\\BACKLOG.md:156 |
| 527 | 11-23 | aac93272 | "test StemWave's 33 catalogue entries on the carbon" / "you can download them" | decision | Harvesta | P requirements\\BACKLOG.md:246 |
| 528 | 11-23 | 39164e15 | "send message to V1. to Triage HV-192 first." | process | Harvesta | P requirements\\BACKLOG.md:102 |
| 529 | 11-23 | d73e73e1 | "full end-to-end clean installation of the software and all of the drivers for a particular controller that I don't have works well" (e.g. N | feature | Harvesta | P requirements\\BACKLOG.md:263 |
| 530 | 11-23 | d73e73e1 | "Preferences tab is missing a bunch of things. Some... grayed out and non-clickable... all of the features as described in Traktor Pro 4 are | bug/feature | Harvesta | V |
| 531 | 11-23 | d73e73e1 | "adding and configuring new controllers doesn't seem to be intuitive, and we might have over-engineered" | ui | Harvesta | V |
| 532 | 11-23 | e13b35e0 | "drop the record box skin idea completely." Serato "wise to bring over, specifically for vinyl DJs" | decision | Harvesta | U |
| 533 | 11-23 | 39164e15 | "hold 1.1. ... still alot of unfinished tasks, bugs and inclusions before we go to 1.1" | decision | Harvesta | V |
| 534 | 11-23 | 39164e15 | "I want to make 1.1 a big one... fix all the open bugs and the outstanding requests... take stock take and replay back to me." | decision | Harvesta | P requirements\\BACKLOG.md:105 |
| 535 | 11-23 | 39164e15 | "I need to see 'dark booth', the 'setup guide restyle' and the 'loop deck'." ; "Bring HV-179 and HV-139 forward" ; "proceed with HV-194, 195 | process | Harvesta | V |
| 536 | 11-23 | 39164e15 | "why are (HV-160, 133, 135, 137, 138, 141, 169, 170, 180-182) pending? ... im ok to slip on dates, to get these features built." (put in 1.1 | decision | Harvesta | V |
| 537 | 11-23 | 39164e15 | "no more than 8" simultaneous loops; "tempo fader can be removed... move grid and queue bar down the bottom can also be removed" for loop de | feature | Harvesta | P requirements\\BACKLOG.md:197 |
| 538 | 11-23 | 39164e15 | "8 possible queue marks... unshift playing the loop, and when you shift you can trigger the queue so they play on press" (X1 loop deck; sync | feature | Harvesta | P requirements\\BACKLOG.md:227 |
| 539 | 11-23 | 39164e15 | "8 rows in the loop deck... possibility of maybe 2 loop decks"; transport row removed | feature | Harvesta | P requirements\\BACKLOG.md:179 |
| 540 | 11-23 | 39164e15 | "On the X1... press the load on that particular loop deck and open the browse for the loops... select them with the load encoder." | feature | Harvesta | V |
| 541 | 11-23 | 39164e15 | "loops to be in a playlist or found somewhere in the browser... click on them and rename them" | feature | Harvesta | V |
| 542 | 11-23 | 39164e15 | "add key and make the key highlight to match current playing track" ; "inherit the song's key for deck loops" ; next bar quantise | feature | Harvesta | V |
| 543 | 11-23 | 39164e15 | "for each loop the buttons need to be smaller. and i need a place where the name of the loop is displayed... some buttons hidden and show on | ui | Harvesta | P requirements\\BACKLOG.md:227 |
| 544 | 11-23 | 39164e15 | "option allow the user to expand the loopdeck to span two deck slots (one above the other)... A small, B medium, recommendation large, two-d | feature/ui | Harvesta | V |
| 545 | 11-23 | 39164e15 | "default beat loop for the deck... all recordings will be recorded at 16, but anything running at 8 will still loop at 8" | feature | Harvesta | V |
| 546 | 11-23 | 39164e15 | "1. 4, 8, 16 and 32 beats... allow, and extend the deck to fit the longer sample." | decision | Harvesta | V |
| 547 | 11-24 | 39164e15 | "beat sync isnt a hard requirement, its my playing preference. the option to turn sync on, with tempo sync and beat sync as options" | feature | Harvesta | V |
| 548 | 11-24 | 39164e15 | "Is there a design tool... live? Can we take the loop deck... into there so we can manipulate the design language live?" ; look at SOOPERLOO | process/product-idea | Harvesta | P requirements\\BACKLOG.md:197 |
| 549 | 11-24 | 39164e15 | "Yes to both. I also permit you downloading to Inspect/use the code." (SooperLooper) | decision | Harvesta | U |
| 550 | 11-24 | 39164e15 | "On the XL view id like 2 dials... 1 dial for loop start and the other for loop end." ; later "Loop Slide. And loop stretch." | feature | Harvesta | V |
| 551 | 11-24 | 39164e15 | "Design is ok for now. There are two more dials but they can come later." | decision | Harvesta | V |
| 552 | 11-24 | 39164e15 | "add FX1 and FX2 for the whole loop deck. with option to add fx1/fx2 to each loop individually." | feature | Harvesta | V |
| 553 | 11-24 | 39164e15 | "If only loop 3 of 6 has FX1... Loopdeck FX1 button should (look) be depressed. Once you select... all loops (6 of 6)" | feature | Harvesta | V |
| 554 | 11-24 | 39164e15 | "the loop row should show tempo for loop. while the loopdeck should have deck tempo displayed." | ui | Harvesta | V |
| 555 | 11-24 | 39164e15 | "where is the drum fill deck?" -> "pattern player." ; "leave it in v1.2. it needs the same level of work as loopdeck." (patterndeck) | feature | Harvesta | V |
| 556 | 11-24 | 39164e15 | "we need a smallish pattern sequencer that would fit our needs. this leaves out full feature installations like machine, ableton and serato  | constraint | Harvesta | V |
| 557 | 11-24 | 39164e15 | "I think all we need is 3 sizes. single deck would have mini and small. then the two deck view would be the Large." (loop & pattern deck) | decision | Harvesta | V |
| 558 | 11-24 | 39164e15 | "the waveforms need a little more fidelity" ; "finer slices is fine" | ui | Harvesta | P requirements\\BACKLOG.md:227 |
| 559 | 11-24 | 39164e15 | "mute the brightness of the red... lets try #bf522c. 2. everywhere." | ui | Harvesta | U |
| 560 | 11-24 | 39164e15 | "create the design canvas for patterndeck. for the XL size... study the other tools on the market and borrow as much as we can, so as not to | process | Harvesta | V |
| 561 | 11-24 | 39164e15 | "im ok to take the best of breed or a mix or combine sounds from the better sound libraries." (pattern deck sounds) | decision | Harvesta | V |
| 562 | 11-24 | 39164e15 | "When the loop deck extra large is selected, we must automatically go to 4 deck layout... intelligent selection" | feature | Harvesta | V |
| 563 | 11-24 | 39164e15 | "a warning... you're covering, overriding, replacing a deck that's playing... you shouldn't be able to swap out a deck that's playing." | feature | Harvesta | V |
| 564 | 11-24 | 39164e15 | "introduce a cue (stab) function for each lane... eight bottom buttons - normal press to play the sound. with hotcue pressed they cue. with  | feature | Harvesta | V |
| 565 | 11-24 | 39164e15 | "play only while held" (stab) | feature | Harvesta | V |
| 566 | 11-24 | aa7fc9a1 | "We need a way to test functionality without thrashing the CPU." ; "why isn't there any type of throttle management, heat management" | process/feature | Harvesta | V |
| 567 | 11-24 | aa7fc9a1 | "Why would we be redrawing every single visual effect every frame?... only waveforms moving at fast frame rate... 70% of the screen is stati | feature | Harvesta | P requirements\\BACKLOG.md:240 |
| 568 | 11-24 | aa7fc9a1 | "look at every bit of code... make our approach more efficient and as lightweight as possible, but without limiting functionality" | ethos | Harvesta | V |
| 569 | 11-24 | aa7fc9a1 | "Above all our code should be lightweight and efficient. Both in developing. As well as in usage. If rust is not the tool then we need to fi | ethos | Harvesta | V |
| 570 | 11-24 | aa7fc9a1 | "I need these things developed into a single candidate before we go to the yoga for testing" (all outstanding items) | process | Harvesta | V |
| 571 | 11-24 | aa7fc9a1 | "i never personally state '30 days and 200 MB'... lets try these limits and adjust" ; "happy for you to speed up development by 20%" | decision | Harvesta | U |
| 572 | 11-24 | aa7fc9a1 | "design how Combine and Harvesta saves configuration profiles, and controller mappings... single / separate files" | feature | Harvesta | P requirements\\BACKLOG.md:297 |
| 573 | 11-24 | aa7fc9a1 | "map left X1 for one task, and right X1 for something different, so the settings file needs to distinctly know either my unit" | feature | Harvesta | P requirements\\BACKLOG.md:102 |
| 574 | 11-24 | aa7fc9a1 | "Harvesta should ask for new X1s. New devices in general need to go through a new setup and configuration process." | feature | Harvesta | V |
| 575 | 11-25 | aa7fc9a1 | "1.2 should include HV158, HV196, HV226, HV227, HV190, HV191, HV157. And HV115, HV201, HV202, HV124, HV161... fix the open bugs as well." | decision | Harvesta | V |
| 576 | 11-25 | aa7fc9a1 | "stems freeze... the whole deck stopped, not just one of the stems... I had to prompt it a couple of times" | bug | Harvesta | V |
| 577 | 11-25 | aa7fc9a1 | "1.1.0int.53 ... still using the old logos"; "rename to 1.0.3-int.N" (int numbering below 1.1) | bug/process | Harvesta | U |
| 578 | 11-25 | aa7fc9a1 | "the new logo is the COMBINE logo. old harvesta logo is to be removed. use the new one everywhere" ; "use the 28 versions and resize" | ui | Harvesta | V |
| 579 | 11-25 | aa7fc9a1 | "stems... took a minute with no status as i loaded a song, pressed the STEM button... quality of the vocals was average to low." | bug | Harvesta | P requirements\\BACKLOG.md:151 |
| 580 | 11-25 | aa7fc9a1 | "DJmode set to default for now. but when DJing i will be looking to set aggressive." | decision | Harvesta | V |
| 581 | 11-25 | aa7fc9a1 | "once a track is finished, play does nothing. hitting cue should take you to a cue point and stay paused until play is pressed." | bug | Harvesta | V |
| 582 | 11-25 | aa7fc9a1 | "Lets not chase the unexplained late audio a release blocker." ; "1. Fix before 1.1. 2. Move it aside." | decision | Harvesta | V |
| 583 | 11-25 | aa7fc9a1 | "how do i set the Loop Decks to 4? ... that setting seems like its in the wrong space." | ui | Harvesta | V |
| 584 | 11-26 | aa7fc9a1 | "most often the lid should not be changing position in any scenario" (DJ mode; lid/display duplication, 1.2) | feature | Harvesta | V |
| 585 | 11-26 | aa7fc9a1 | "DJing only occurs on 'mains power only'." | constraint | Harvesta | V |
| 586 | 11-26 | aa7fc9a1 | "is this going to be a continued issue... not being able to play music continuously... priority problem to overcome" (Yoga heat / CPU) | bug | Harvesta | U |
| 587 | 11-26 | aa7fc9a1 | "I'm getting clicks and blips in the audio." (mini PC; stems off still prevalent) | bug | Harvesta | P requirements\\BACKLOG.md:313 |
| 588 | 11-26 | aa7fc9a1 | "yes, publish 1.1" ; "loop deck accepted for 1.1" | decision | Harvesta | V |
| 589 | 11-26 | e13b35e0 | "an MCP server for each of the apps... connect their own agent... configure their controllers, their personal settings" | product-idea | Harvesta | P requirements\\BACKLOG-v2.md:160 |
| 590 | 11-26 | aa7fc9a1 | "HV-240 as 1.1.1." ; "should we not be looking for 1.1.1? and not a feature release just yet? ... Yes, 1.1.1 first" | decision | Harvesta | P requirements\\BACKLOG.md:213 |
| 591 | 11-26 | aa7fc9a1 | "you have the simple square logo (mark) both in black and white. monochrome to use for taskbar logo" | ui | Harvesta | V |
| 592 | 11-26 | aa7fc9a1 | "make the github repo more searchable/findable... draft the topics and readme. only for harvesta-releases" ; "remove free from both" | process | Harvesta | U |
| 593 | 11-26 | aa7fc9a1 | "add this C:\Claude\Combine\screenshot.png to github" ; "add the new logo to github" | process | Harvesta | P requirements\\BACKLOG.md:134 |
| 594 | 11-26 | aa7fc9a1 | "Use the square logo. With 'harvesta' written in helvetica font. Very thin and simple." (installer) | ui | Harvesta | P requirements\\BACKLOG.md:315 |
| 595 | 11-26 | aa7fc9a1 | "the mark (box) must be the same height of the 'Harvesta' text. Harvesta is written with a capital 'H' always. ...a little big on both optio | ui/constraint | Harvesta | P requirements\\BACKLOG.md:240 |
| 596 | 11-26 | aa7fc9a1 | "now justify the logo 'left'" | ui | Harvesta | P requirements\\BACKLOG.md:134 |
| 597 | 11-26 | aa7fc9a1 | "'freeze when the app takes a screenshot of itself' goes into 1.1.1. along with my tweaks." | bug | Harvesta | P requirements\\BACKLOG.md:102 |
| 598 | 11-27 | aa7fc9a1 | "installer and the splash screen they both need work... the first time around I didn't get the configuration page... a guide to walk me thro | bug | Harvesta | P requirements\\BACKLOG.md:102 |
| 599 | 11-27 | aa7fc9a1 | "preferences page is only able to be moved inside the Harvester window" ; header "doesn't actually go all the way to the edge" | bug | Harvesta | P requirements\\BACKLOG.md:227 |
| 600 | 11-27 | aa7fc9a1 | "when I scroll audio setup... the background browser scrolls rather than the audio setup page" | bug | Harvesta | P requirements\\BACKLOG.md:156 |
| 601 | 11-27 | aa7fc9a1 | "some of the elements are slightly big... audio routing... taking up a lot of space" ; "tightening but makes sure its still visual cohesive. | ui | Harvesta | U |
| 602 | 11-27 | aa7fc9a1 | "Input routing... all grayed out"; "Transport page... a lot going on... does everything belong on this page" | bug/ui | Harvesta | P requirements\\BACKLOG.md:243 |
| 603 | 11-27 | aa7fc9a1 | "the logo is unreadable and also the wrong one. it should be just the mark (monoArtboard-1-copy@0.3x.png) with 'Harvesta' writing in text to | bug/ui | Harvesta | P requirements\\BACKLOG.md:334 |
| 604 | 11-27 | aa7fc9a1 | "two grey headers with version numbers... we should keep the lower one" | ui | Harvesta | P requirements\\BACKLOG.md:334 |
| 605 | 11-27 | aa7fc9a1 | "splash screen I like the stacked mark above the combine and harvester writing in capitals. ... picture A." | ui/decision | Harvesta | V |
| 606 | 11-27 | aa7fc9a1 | 1.1.1: "be cautious that we don't run off the page" ; Controller Manager advanced device setup buttons push off right; controller preference | bug | Harvesta | P requirements\\BACKLOG.md:90 |
| 607 | 11-27 | aa7fc9a1 | "let the user be able to expand the preferences page" ; layout manager buttons hard against edge, "Move down falls off the edge"; "smaller t | ui | Harvesta | P requirements\\BACKLOG.md:227 |
| 608 | 11-27 | aa7fc9a1 | "I didn't complete the full test in 'dev1-prefs-window-checklist.md'. you can complete the bits i didn't respond to" | process | Harvesta | P requirements\\BACKLOG.md:200 |
| 609 | 11-28 | aa7fc9a1 | "In Harvester, a version picker to select the original song or the DJ version" | feature | Harvesta | P requirements\\BACKLOG-v2.md:75 |
| 610 | 11-28 | aa7fc9a1 | "below each of those decks... a classic visual design... large dial analog feeling mixer... vinyl style." | ui | Harvesta | P requirements\\BACKLOG.md:179 |
| 611 | 11-28 | aa7fc9a1 | brother's needs: "a mixer design... analog feeling, a DJ deck layout... vinyl feeling, and a mode of play that is vinyl feeling" | feature | Harvesta | P requirements\\BACKLOG.md:370 |
| 612 | 11-28 | aa7fc9a1 | nightowl skin/bridge: "build the same integration... so that these... can be dropped... with no editing" (skin/bridge compatibility) | feature | Harvesta | U |
| 613 | 11-28 | aa7fc9a1 | "I don't want to recreate Harvest in a new language, so that's out of the question." ; create a conversion tool, organic ad hoc; recreate br | decision | Harvesta | P requirements\\BACKLOG.md:367 |
| 614 | 11-28 | aa7fc9a1 | brother's skins "are not the gigs... just for him to be playing at home... priority of it being stable or fully feature rich might not need  | constraint | Harvesta | U |
| 615 | 11-28 | aa7fc9a1 | "see the buttons that are cut off at the bottom" | bug | Harvesta | P requirements\\BACKLOG.md:147 |
| 616 | 11-28 | aa7fc9a1 | "the control manager, under 'your controllers' ... list the existing controllers... the models.. or the drivers versions" | feature | Harvesta | P requirements\\BACKLOG-v2.md:110 |
| 617 | 11-28 | aa7fc9a1 | "controllers... are not built-in controllers" ; "create the controllers section in a table... name... icon for editing... add controller...  | ui/feature | Harvesta | P requirements\\BACKLOG.md:90 |
| 618 | 11-28 | aa7fc9a1 | "name the controllers... serial number between the two... driver versions"; firmware later | feature | Harvesta | P requirements\\ROADMAP.md:472 |
| 619 | 11-28 | aa7fc9a1 | "Harvester never ships or installs the maker's... controller maker's software." ; "I don't want to carry drivers in our packs" ; curate link | constraint | Harvesta | P requirements\\ROADMAP.md:473 |
| 620 | 11-28 | aa7fc9a1 | "scan for controllers, check to see if they're recognized... List the controllers in a table" | feature | Harvesta | P requirements\\BACKLOG.md:155 |
| 621 | 11-28 | aa7fc9a1 | "automated, or at least the best effort in mapping the key elements of the controller... best of breed... easier, more intuitive" | feature | Harvesta | P requirements\\ROADMAP.md:473 |
| 622 | 11-28 | aa7fc9a1 | "visual mapper for the top 5 controllers... clickable picture; buttons colour up as X1 does; right click to map MIDI" | feature | Harvesta | P requirements\\BACKLOG.md:90 |
| 623 | 11-28 | aa7fc9a1 | "attribute that controller to deck 1 through to A, B, C, D" ; on-screen controller deck later | feature | Harvesta | P requirements\\BACKLOG.md:102 |
| 624 | 11-28 | aa7fc9a1 | "a single mapping tool that gives them a visual representation of the controller... a lot more intuitive." | feature | Harvesta | P requirements\\BACKLOG.md:179 |
| 625 | 11-28 | aa7fc9a1 | brother (Mixtrack Numark) is first test case; save to personal config; "drop down and say this is vinyl mode configuration" | feature | Harvesta | P requirements\\BACKLOG.md:360 |
| 626 | 11-28 | aa7fc9a1 | "everything that we've just spoken about should be delivered in version 1.2." (controller work) | decision | Harvesta | V |
| 627 | 11-28 | aa7fc9a1 | "when I bring the channel fader down, I'm still showing the LEDs lighting all the way to the top." | bug | Harvesta | U |
| 628 | 11-28 | aa7fc9a1 | "move to Traktor's layout... resizing things to be a little bit bigger... commonality." ; mixer too cramped | ui | Harvesta | P requirements\\ROADMAP.md:475 |
| 629 | 11-28 | aa7fc9a1 | "another button called Enhance" next to Move/Grid/Cue; option to show/hide gain, filter, FX, key, pan column in mixer | feature/ui | Harvesta | P requirements\\BACKLOG.md:227 |
| 630 | 11-28 | aa7fc9a1 | "most DJs will keep the gain at the top of the mixer to avoid clipping" ; "start with 1.1.2. And all of the enhanced features can be in 1.2. | decision | Harvesta | P requirements\\BACKLOG.md:90 |
| 631 | 11-28 | aa7fc9a1 | vinyl mode: "touch the focused section... it should act as if I was grabbing the vinyl... slow and speed up with my finger dragging" | feature | Harvesta | U |
| 632 | 11-28 | aa7fc9a1 | cue mode waveform click: "should not stop playing... jump... in lots of 1, 2, 4, 8, and 16s... snap to beat, snap to grid" | feature/bug | Harvesta | P requirements\\BACKLOG-v2.md:114 |
| 633 | 11-28 | aa7fc9a1 | full-song waveform click should jump to phrase boundary ("16 or 32 Q mark, or virtual Q mark"); "16 and 32 beats... preference for B", user- | feature | Harvesta | P requirements\\BACKLOG.md:365 |
| 634 | 11-28 | aa7fc9a1 | "Use this [djoid.io] for visual layout and design." | process | Harvesta | P requirements\\feature-options-2026-11-29.md:24 |
| 635 | 11-29 | aa7fc9a1 | "Fix notes first" ; "publish 1.1.1." / "just publish v1.1.1" | process | Harvesta | P requirements\\BACKLOG.md:219 |
| 636 | 10-21 | 5cc27995 | is there a way to make a small gui to handle the config ? | feature | MWBlite | P requirements\\BACKLOG.md:133 |
| 637 | 10-21 | 5cc27995 | an executable that installs it as an app, copies the files into an program folder. | feature | MWBlite | P requirements\\BACKLOG-v2.md:102 |
| 638 | 10-21 | 5cc27995 | make pairing easier, like a pairing code | feature | MWBlite | P requirements\\BACKLOG.md:240 |
| 639 | 10-21 | 5cc27995 | add a visual layout editor to drag the PCs around | feature | MWBlite | P requirements\\BACKLOG-v2.md:115 |
| 640 | 10-21 | 5cc27995 | drag and drop files from one pc to the other. | feature | MWBlite | P requirements\\BACKLOG-v2.md:115 |
| 641 | 10-21 | 5cc27995 | allow copying folders and multiple files. | feature | MWBlite | P requirements\\BACKLOG-v2.md:113 |
| 642 | 10-21 | 5cc27995 | do we still need the security key anymore considering the easier connection method. | decision | MWBlite | U |
| 643 | 10-21 | 5cc27995 | the install package runs into some issues on the install, when installing over the top of old versions. | bug | MWBlite | P requirements\\BACKLOG-v2.md:110 |
| 644 | 10-21 | 5cc27995 | I don't have money to put into subscriptions and maintaining this thing and getting a certificate. | constraint | MWBlite | U |
| 645 | 10-21 | 5cc27995 | update check, where we put this application on GitHub and then the update. | feature | MWBlite | P requirements\\BACKLOG.md:156 |
| 646 | 10-21 | 5cc27995 | Making this a little bit smaller would be helpful. | ethos | MWBlite | U |
| 647 | 10-21 | 5cc27995 | checking the settings, testing the firewall, reconnecting after sleep, and any network changes. | feature | MWBlite | P requirements\\BACKLOG.md:156 |
| 648 | 10-21 | 5cc27995 | file transfer progress, and a status on the tray for the transfer | feature | MWBlite | P requirements\\BACKLOG-v2.md:80 |
| 649 | 10-21 | 5cc27995 | We can leave off any other operating system development for the minute and sign certificate stuff. | decision | MWBlite | U |
| 650 | 10-22 | 5cc27995 | fix the ::ffff address display. | bug | MWBlite | U |
| 651 | 10-22 | 5cc27995 | modernise the intall process, the dailogue box, system tray red/green icon and the settings control panel. | ui | MWBlite | U |
| 652 | 10-22 | 5cc27995 | on the installation dialogue ensure the version is listed predominantly. | ui | MWBlite | U |
| 653 | 10-22 | 5cc27995 | add a 'details' or 'about' menu item with all the app details... links to github and version status note, and the option to update. | feature | MWBlite | P requirements\\BACKLOG.md:156 |
| 654 | 10-22 | 5cc27995 | next is to develop the linux version. | decision | MWBlite | P requirements\\BACKLOG.md:90 |
| 655 | 11-03 | 5cc27995 | when both computers have been asleep for some time. Ill start them up and MWBlite wont connect. | bug | MWBlite | U |
| 656 | 11-03 | 5cc27995 | mouse is a little slow on the other computer... updated both, mouse speed is better now, make it default | bug | MWBlite | P requirements\\BACKLOG.md:147 |
| 657 | 11-03 | 5cc27995 | Firstly i dont have a linux workstation to test, so that has to wait. | constraint | MWBlite | U |
| 658 | 11-03 | 5cc27995 | Yes it should be "apply and close" (like OK in classic Windows dialogs. | ui | MWBlite | P requirements\\BACKLOG-v2.md:102 |
| 659 | 11-03 | 5cc27995 | add signed release and stronger handshake. then publish | feature | MWBlite | P requirements\\BACKLOG.md:102 |
| 660 | 11-04 | 5cc27995 | when selecting to install updates automatically, it should indeed auto update silently in the background | feature | MWBlite | P requirements\\BACKLOG.md:102 |
| 661 | 11-04 | 5cc27995 | 'line up screens' function is lagging in execution and seemingly doesnt work | bug | MWBlite | U |
| 662 | 11-04 | 5cc27995 | the keyboard isnt working across different desktops. Mouse is ok. | bug | MWBlite | U |
| 663 | 11-04 | 5cc27995 | How can we incorporate my Android phone.? | product-idea | MWBlite | P requirements\\BACKLOG-v2.md:102 |
| 664 | 11-04 | 5cc27995 | Samsung Galaxy S24 Ultra. Also, i dont want this feature unless it is absolutely flawless. | constraint | MWBlite | U |
| 665 | 11-08 | 49ece97e | send any changes to MWBlite to 'MWBlite -Dev' chat. | process | MWBlite | V |
| 666 | 11-08 | 49ece97e | MWBlite may be interferring, mouse is a little laggy | bug | MWBlite | U |
| 667 | 11-11 | 5cc27995 | i get these hangs sometimes when copying files | bug | MWBlite | U |
| 668 | 11-03 | 410509ad | for our situation we dont need AI. Im happy with a guestimate preset or some options | decision | Other | U |
| 669 | 11-03 | 410509ad | why are the waveforms such strong colours. make then exactly as the original reference images and ensure waveform has fidelity to the audio  | ui | Other | P requirements\\BACKLOG.md:147 |
| 670 | 11-03 | 410509ad | every item you find inthe user manual must be introduced like for like. | feature | Other | P requirements\\BACKLOG.md:90 |
| 671 | 11-13 | a2c5a833 | we haven't got things labeled effectively, and we don't have an architecture plan... agree a string of names... marketable | process | Other | P requirements\\NAMES-v2.md:5 |
| 672 | 11-13 | a2c5a833 | Kit, Hub and Engine are fine too | decision | Other | V |
| 673 | 11-13 | a2c5a833 | keep combine pro as the family name for everything. Harvester is the DJ tool. Combine console and combined link are fine to keep | decision | Other | V |
| 674 | 11-13 | a2c5a833 | give me a 1 page summary of the solution and its architecture. send me that summary as a file docx | process | Other | P requirements\\BACKLOG.md:151 |
| 675 | 11-13 | a2c5a833 | keep the project closed for now, and dont change the code, i will remedy all issues as we progress to public in 2 years. | decision | Other | V |
| 676 | 11-13 | a2c5a833 | Yes, one roadmap | decision | Other | T |
| 677 | 11-13 | a2c5a833 | Don't look into trademarking. I'm not interested. | constraint | Other | U |
| 678 | 11-13 | a2c5a833 | for every tool that we analyze, if there is a way of working that is better... incorporate those ideas... best of breed | ethos | Other | V |
| 679 | 11-13 | a2c5a833 | Choose all nine | decision | Other | V |
| 680 | 11-13 | a2c5a833 | do another summary, this time describe all the features. make it 2 pages. | process | Other | P requirements\\BACKLOG.md:90 |
| 681 | 11-13 | a2c5a833 | Delete the page overview/summary. Its a useless product and I dont need it. | process | Other | V |
| 682 | 11-13 | a2c5a833 | Whats a good tool to help with visual design? Figcraft? / lets setup figcraft | process | Other | P requirements\\BACKLOG.md:179 |
| 683 | 11-13 | a2c5a833 | make sure that anything with Harvester as the base really does align precisely to the look and feel and visual cues... size of the buttons,  | ui | Other | V |
| 684 | 11-15 | a2c5a833 | Ask the decisions again one at a time | process | Other | P requirements\\BACKLOG-v2.md:114 |
| 685 | 11-15 | 69393020 | stop with the recommendations and withholding information like that | process | Other | V |
| 686 | 11-15 | a2c5a833 | recommendation of which chat is the one harvester chat... I need to be able to talk to one of you only as the main chat | process | Other | V |
| 687 | 11-15 | a2c5a833 | agreements with Native Instruments, Serato, Mixxx (vendors; individually; managed by contract manager and general counsel) | constraint | Other | P requirements\\ROADMAP.md:172 |
| 688 | 11-15 | a2c5a833 | NI... a blanket yes to everything they've got. ...It always gets a row in the sendback list. | constraint | Other | V |
| 689 | 11-15 | a2c5a833 | You can download mixed source code, that's fine | decision | Other | V |
| 690 | 11-15 | a2c5a833 | Don't wait | process | Other | V |
| 691 | 11-15 | a2c5a833 | Make sure all decisions and requests are propagated to all chat and subagents | process | Other | V |
| 692 | 11-15 | a2c5a833 | Ensure all questions and decisions are brought here from them for me to answer | process | Other | V |
| 693 | 11-15 | a2c5a833 | For the last hour... We can go full throttle. | process | Other | P requirements\\BACKLOG.md:90 |
| 694 | 11-15 | a2c5a833 | copy all of the music that you can find on the Carbon over to the yoga; after testing set everything back to sleep and shut the yoga down | process | Other | V |
| 695 | 11-15 | a2c5a833 | edit the 'send-back ledger' with things you need the commercial manager to work on. remove everything else. | process | Other | V |
| 696 | 11-15 | a2c5a833 | NI agreement's wording covers iZotope and NI USA... visual references have been agreed to as well. | constraint | Other | V |
| 697 | 11-15 | a2c5a833 | the art coming out of FIGCRAFT is terrible. what can we do to get some higher quality art out of you ? | ui | Other | P requirements\\BACKLOG-v2.md:112 |
| 698 | 11-15 | a2c5a833 | give me a prompt and I'll ask google gemini or google stitch to produce this | process | Other | U |
| 699 | 11-15 | a2c5a833 | Skip the music file copy.. 326 is ok for this stage. | decision | Other | V |
| 700 | 11-15 | a2c5a833 | Don't waste time. Keep developing other tranches of work overnight | process | Other | V |
| 701 | 11-16 | e13b35e0 | is that the best pioneer / alpha theta CDJ-3000 emulator out there? any other repos worth looking at? feel free to pull and test | process | Other | U |
| 702 | 11-16 | a2c5a833 | commercial manager notified me that Signalsmith Audio, Meta AI Research, Deep Symmetry, inMusic and zplane have been passed | constraint | Other | V |
| 703 | 11-16 | a2c5a833 | you have Claude usage all to yourself. speed things up, launch extra agents | process | Other | V |
| 704 | 11-16 | a2c5a833 | spare tokens.. give the subagents better models. slightly higher effort; after 9pm we go back to previous agent setup | process | Other | V |
| 705 | 11-16 | e13b35e0 | clear the blind spots.. theyre too personal. stay feature and tech focused | ethos | Other | P memory\\feature-tech-focus-no-personal.md:13 |
| 706 | 11-16 | e13b35e0 | make feature candidates... identify what we can pass to the planning chats | process | Other | V |
| 707 | 11-16 | a2c5a833 | lets reset the agents to where they were before again | process | Other | V |
| 708 | 11-16 | e13b35e0 | Review. Analyse. thedjtoolbox.com ; "use brave to login" | process | Other | U |
| 709 | 11-16 | e13b35e0 | what can we borrow from thedjtoolbox... stems processing? | process | Other | U |
| 710 | 11-16 | e13b35e0 | Pete... has offered us to look over his code and borrow what we need. Letters to commercial manager | constraint | Other | V |
| 711 | 11-16 | 7c90b3eb | final Logo creation and making .ai vector file... best way to take a JPG and turn it into a proper vector | process | Other | U |
| 712 | 11-16 | 7c90b3eb | ARTCRAFTS 'vectorcraft' can you use that instead of illustrator. | process | Other | U |
| 713 | 11-16 | 7c90b3eb | give me prompts for gemini to get what you want | process | Other | P memory\\harvesta-reqs-dev-split.md:22 |
| 714 | 11-17 | a2c5a833 | Leave virtual DJ and DJ aside. Just read the manuals for now. | process | Other | V |
| 715 | 11-17 | a2c5a833 | Yes, you're okay to download the 3 study files to the mini PC. | decision | Other | V |
| 716 | 11-17 | a2c5a833 | Ask me questions about the new features that arrived tonight. To finalise and backlog | process | Other | U |
| 717 | 11-18 | a2c5a833 | "You can keep or delete the research work on the carbon. Permission granted." | decision | Other | V |
| 718 | 11-18 | 69393020 | "i need a name for the project. to tie everything together" ; COMBINE chosen as "merges or integrates the other tools through the one engine | decision | Other | V |
| 719 | 11-18 | 69393020 | "yes drop pro.. until we have multiple versions." | decision | Other | V |
| 720 | 11-18 | 69393020 | "drop the trademark check. this is not part of this project." | decision | Other | V |
| 721 | 11-18 | 69393020 | "'combine' is not a typeface. but the other text is just Harvesta light." ; "the word Harvesta, Bloom, engine.. etc are in Helvetica." | ui/constraint | Other | P requirements\\BACKLOG.md:50 |
| 722 | 11-18 | 69393020 | "delete all of your images. use mine. ask for more instead of generating." | constraint | Other | V |
| 723 | 11-18 | 69393020 | "API doesnt need a logo." ; logo "to go on the banner, or splash page before the app starts" | ui | Other | V |
| 724 | 11-18 | a2c5a833 | "3. AudioLink, PackMan and DevKit." (component names chosen); "(a) use advanced panel." | decision | Other | U |
| 725 | 11-18 | a2c5a833 | "You need to gather your questions better and wait for answers. This was atrociously handled" | process | Other | V |
| 726 | 11-18 | 0179da3c | "The policies outline by you today weren't followed" | process | Other | U |
| 727 | 11-18 | a2c5a833 | "im running out of weekly credits. we need to ramp down work to necessary tasks." | constraint | Other | V |
| 728 | 11-19 | a2c5a833 | "Dont run agents, do the work yourself" | process | Other | V |
| 729 | 11-19 | a2c5a833 | "why are planning documents in a software version? can we separate them?" ; "consolidate everything into a single location" ; "make the gith | process/constraint | Other | P requirements\\ROADMAP.md:301 |
| 730 | 11-19 | a2c5a833 | "create a private planning repo on GitHub for the planning documents. but only keep planning documents there. code... 'code repo' and releas | decision | Other | V |
| 731 | 11-21 | aac93272 | "what can we make using the best code from every vendor and tool? Truly a best of breed tool." (vendor alliance; Ableton latest member) | ethos | Other | V |
| 732 | 11-22 | aac93272 | "Instruction all the agents with a frugal but effective model plan... sonnet and haiku being the standard at least." | process | Other | V |
| 733 | 11-22 | aac93272 | "look at all of the chats... compact any context... make them as lightweight as possible" | process | Other | U |
| 734 | 11-23 | aac93272 | "pass it to the MWBlite-Dev chat" (MWBlite routing) ; "drop LoopRecorder 'deck layout' visual" | process | Other | P requirements\\BACKLOG.md:90 |
| 735 | 11-23 | c73d39a4 | "actively poll and control all the agents in your remit. (dev, test and release)" | process | Other | V |
| 736 | 11-23 | c73d39a4 | "ensure you report back to V1,V2,V3 chat as needed for continuation" | process | Other | P requirements\\BACKLOG.md:102 |
| 737 | 11-23 | 39164e15 | "from now on V1 and v2 are both at the same level and relinquish authority to this chat... their job is to curate the backlogs... you run th | process | Other | V |
| 738 | 11-23 | 39164e15 | "YOGA holds nothing important. and eventually will be formated" ; "you can manipulate the Yogas power settings as you see fit." | constraint | Other | V |
| 739 | 11-23 | 39164e15 | "Delete the data folders in all 11 listed folders (about 20 GB)" ; "yes to the standing cleanup" | decision | Other | P handoff\\packaging-handoff-2026-11-24.md:18 |
| 740 | 11-24 | 39164e15 | "yes to the HV-178 run folders on the Yoga can be cleaned automatically" ; "perform a deep clean of the YOGA... downloads folders, data fold | decision | Other | U |
| 741 | 11-24 | 39164e15 | "Lets clear the context windows for all the chats." | process | Other | V |
| 742 | 11-24 | aa7fc9a1 | "Yoga has been on for a long while now Consistently... Our tests run too aggressively" | process | Other | V |
| 743 | 11-24 | aa7fc9a1 | "No more thrash testing and spiking the CPU for no reason. Soaks that take too long are also unnecessary." ; target tests "specifically and  | process | Other | V |
| 744 | 11-25 | aa7fc9a1 | "monitor live temps" instead of waiting; "Raise the start limit to 58 C" | process | Other | V |
| 745 | 11-25 | aa7fc9a1 | "Can we deactivate Lenovo Vantage... I want nothing running in the background from Lenovo, and almost nothing from Microsoft. Only the bare  | constraint | Other | V |
| 746 | 11-25 | aa7fc9a1 | "limit the connections... and the overhead of our tester on the Yoga." | process | Other | V |
| 747 | 11-25 | aa7fc9a1 | "Absolutely kill lenovo vantage and other lenovo apps from both the yoga and the carbon. Uninstall /remove." (later "Remove the Lenovo items | decision | Other | V |
| 748 | 11-25 | aa7fc9a1 | "1 tester for minipc. 1 for the yoga and one for the carbon" ; "always message the tester to reach out to the laptops" | process | Other | V |
| 749 | 11-25 | aa7fc9a1 | "I moved the testers under packaging" | process | Other | P requirements\\BACKLOG.md:48 |
| 750 | 11-25 | aa7fc9a1 | "uninstall all of the Adobe products, uninstall Teams, uninstall Fanatec, uninstall Perplexity." (Carbon) | decision | Other | V |
| 751 | 11-25 | aa7fc9a1 | "you may test the yoga overnight, unattended, on the new candidate" ; "Shut it down the laptops when finished." | decision | Other | V |
| 752 | 11-26 | aa7fc9a1 | "ensure autocompact is on for this chat and all chats in this project." (then disregarded) | process | Other | U |
| 753 | 11-26 | aa7fc9a1 | "you need to clean yoga. remove as much left over versions and data, uninstalling any unnecessary apps." ; "Remove all old harvesta installs | decision | Other | P requirements\\BACKLOG.md:258 |
| 754 | 11-28 | aa7fc9a1 | "Compact all session" | process | Other | P requirements\\BACKLOG.md:134 |
| 755 | 11-28 | aa7fc9a1 | "How can you validate and verify that this project has been fully aligned to everything I say... recorded and delivered" | ethos | Other | U |
| 756 | 11-28 | aa7fc9a1 | "spin up a separate chat. Select the best model... tinker in the background with the audit. Not hindered." ; trace audit "after 12 tomorrow" | process | Other | P requirements\\BACKLOG.md:102 |
| 757 | 11-28 | 3e09c045 | "schedule this activity for tomorrow at 12 lunchtime when token usage is free again" (alignment audit across all chats) | process | Other | U |
| 758 | 11-28 | aa7fc9a1 | "archive all of the chats and agents... recreate each... subordinate to yourself... I don't want it too complicated, but I need all facets c | process | Other | U |
| 759 | 11-28 | aa7fc9a1 | "review all of the plugins, additions, connectors... to make everything... efficient, token friendly... better outcomes in design, coding qu | process | Other | U |
| 760 | 11-28 | aa7fc9a1 | "One chat. researching and discussing new features, or 'prospective features' would be called 'Feature Lab'." | decision | Other | P requirements\\ROADMAP.md:479 |
| 761 | 11-28 | aa7fc9a1 | "yes, set up the 17-chat structure after 12:00 tomorrow" | decision | Other | V |
| 762 | 11-29 | aa7fc9a1 | "change/set all the agents to use a frugal but capable model. i need a lean project." ; "Leave it on Haiku" | process | Other | V |
| 763 | 11-29 | aa7fc9a1 | "Yes, verify RTK" (tooling review) | process | Other | P requirements\\BACKLOG-v2.md:53 |
| 764 | 11-08 | e13b35e0 | I would also like to do a quick review of the features in other DJ tools Serato, or Pioneers recordbox and also mixxx.org | product-idea | V2/Combine | P requirements\\BACKLOG.md:136 |
| 765 | 11-08 | e13b35e0 | i want to choose new additions from a list that we curate (V2.0 backlog) | process | V2/Combine | P requirements\\BACKLOG.md:251 |
| 766 | 11-08 | e13b35e0 | harvesta (and traktors) grid management tools are a little under whelming. id like to look into this at some point. | product-idea | V2/Combine | P requirements\\BACKLOG.md:102 |
| 767 | 11-08 | 49ece97e | ensure anything on the backlog for v2.0 goes through proper design and planning first. | process | V2/Combine | V |
| 768 | 11-08 | 49ece97e | After parity | decision | V2/Combine | V |
| 769 | 11-08 | e13b35e0 | im also rejecting 040, 041 (this is already in traktor). | decision | V2/Combine | V |
| 770 | 11-08 | e13b35e0 | i might need to go through them one by one to validate and choose. | process | V2/Combine | U |
| 771 | 11-08 | e13b35e0 | can you download all the software and Ill enable the tools with accounts | process | V2/Combine | P requirements\\BACKLOG.md:90 |
| 772 | 11-08 | e13b35e0 | work with the REQs chat to sequence time on the laptop. | process | V2/Combine | P requirements\\BACKLOG.md:102 |
| 773 | 11-08 | 49ece97e | I give you permission to be strict with the three new tools (serato, recordbox and mixx) ... I will delete them and all traces | process | V2/Combine | V |
| 774 | 11-08 | 49ece97e | Keep the folders Serato and rekordbox made inside Music for now. just mark them for deletion once done. | constraint | V2/Combine | V |
| 775 | 11-08 | 49ece97e | happy for full decompiles of the three tools... keep the scope limited to our needs for V2.0 | decision | V2/Combine | V |
| 776 | 11-08 | 49ece97e | Im fine to take shortcuts and use copied and translated code. im happy to use that in harvesta v2. | decision | V2/Combine | P requirements\\BACKLOG.md:227 |
| 777 | 11-08 | 49ece97e | harvesta 2 is never going to be open source and stays as a private research platform. | decision | V2/Combine | V |
| 778 | 11-08 | 49ece97e | Ill seek endorsement from mixx to release segements of its code. / legal team who will seek acceptance | process | V2/Combine | V |
| 779 | 11-08 | 49ece97e | "Harvesta Pro V2.0" will also go through a full name change and be called "Combine Pro V2.0" | decision | V2/Combine | V |
| 780 | 11-12 | c73d39a4 | Leave controller manager as it is for now. Postpone it to v2.0 completely | decision | V2/Combine | V |
| 781 | 11-12 | c73d39a4 | Considering v2.0 may change how this is managed im happy to take recommendations on planning and visual design | process | V2/Combine | P requirements\\BACKLOG.md:227 |
| 782 | 11-12 | e13b35e0 | is there anything in this that we can leverage freedj-3000... stems audio isolation engine / time-stretch module and rekordbox reader | product-idea | V2/Combine | P requirements\\BACKLOG-v2.md:75 |
| 783 | 11-12 | c73d39a4 | I'd like to introduce a full mastering suite into harvesta... bring the whole 'ozone 12' module into harvesta as a pop-up to tune, colour an | product-idea | V2/Combine | V |
| 784 | 11-12 | c73d39a4 | build an architecture and approach for how we can extend harvest without taking away from the user interface but continue to add features | decision | V2/Combine | V |
| 785 | 11-12 | c73d39a4 | V1.0 is still be parity (as close as we can be) with V2.0 being next generation including the four seams. | decision | V2/Combine | V |
| 786 | 11-13 | c73d39a4 | create new codebase, if it requires it... yes, own repository | decision | V2/Combine | U |
| 787 | 11-13 | c73d39a4 | keep it Combine Pro... i alternate and shorten the names. | decision | V2/Combine | V |
| 788 | 11-13 | c73d39a4 | methods of sending data that are as low latency as possible would be great. | feature | V2/Combine | U |
| 789 | 11-13 | c73d39a4 | this tool is for me to run personally.. i want to use all the tools directly, and only recreate where its absolutely necessary. | ethos | V2/Combine | V |
| 790 | 11-13 | c73d39a4 | incorporate their code as elements into the modules and engine. i dont want a mix of disjointed tools loading on my laptop. | ethos | V2/Combine | V |
| 791 | 11-13 | c73d39a4 | tell me what licenses i need to buy so i can email the team and buy access even legal acceptance via email | process | V2/Combine | U |
| 792 | 11-13 | c73d39a4 | i downloaded some apps (download folder) also this https://developer.audioshake.ai/ / can you install them. and begin testing | process | V2/Combine | P requirements\\BACKLOG-v2.md:102 |
| 793 | 11-13 | c73d39a4 | I like the look of ableton live.. the master mixing deck look. I am considering this look and concept for the core audio engine | product-idea | V2/Combine | V |
| 794 | 11-13 | a2c5a833 | The DJ module itself needs to be modularized so that I can introduce elements like stems, like VSTs, like drum fill | decision | V2/Combine | U |
| 795 | 11-13 | a2c5a833 | I'd like the version 2 solution to be as simple as possible when it's installed. On one laptop and used by one person. It needs to feel like | ethos | V2/Combine | V |
| 796 | 11-13 | a2c5a833 | expand the DEX options... remix DEX... stems DEX... arpeggio sequencer, synthesizer, drum machine... DEX 5 and 6 and 7 and 8 | feature | V2/Combine | P requirements\\MODULES-v2.md:261 |
| 797 | 11-13 | a2c5a833 | Dex > Decks | decision | V2/Combine | T |
| 798 | 11-13 | a2c5a833 | Pattern player for v1. Drum machine and extra decks for v2. | decision | V2/Combine | V |
| 799 | 11-13 | c73d39a4 | Csn you integrate and pass off any v2/3 planning to that chat for coordination | process | V2/Combine | P requirements\\BACKLOG-v2.md:102 |
| 800 | 11-13 | a2c5a833 | make a development kit or an SDK... so that I don't need to have the whole project up. I can just load the SDK and then create modules | feature | V2/Combine | V |
| 801 | 11-13 | a2c5a833 | Massive X application. That could become another module in its own right | product-idea | V2/Combine | P requirements\\BACKLOG-v2.md:110 |
| 802 | 11-13 | a2c5a833 | how modules are developed, distributed, installed, managed, updated, and then integrated? ... clean laptop and then select those three eleme | feature | V2/Combine | V |
| 803 | 11-13 | a2c5a833 | I don't mind that there's a small core that downloads modules on demand | decision | V2/Combine | V |
| 804 | 11-13 | a2c5a833 | a very small tool that sits in the background that monitors and manages all of the different packages... as light as possible | feature | V2/Combine | V |
| 805 | 11-13 | a2c5a833 | research... the best open standard for plugging software and modules together... CLAP... open architecture | process | V2/Combine | U |
| 806 | 11-13 | a2c5a833 | best-of-breed look at Adobe Artgraph native access to ensure... how they manage applications across that broad ecosystem | process | V2/Combine | U |
| 807 | 11-13 | a2c5a833 | use the CLAP for the open and stable connection, to the engine... VST... for that local connectivity | decision | V2/Combine | P requirements\\BACKLOG-v2.md:102 |
| 808 | 11-13 | a2c5a833 | the development kit needs to enable the singular development of modules, of decks, of each of the major building blocks | feature | V2/Combine | U |
| 809 | 11-13 | a2c5a833 | how all the various DJ tools handle writing CUEs for each song... controller cues as well... effects, filters... stored and saved as code. A | product-idea | V2/Combine | P requirements\\BACKLOG-v2.md:114 |
| 810 | 11-13 | a2c5a833 | playing the raw file in any other format; in Harvester with all of the effects applied because they are written in as code | feature | V2/Combine | V |
| 811 | 11-13 | a2c5a833 | we need to create a combine pro standard that carries all of those features | decision | V2/Combine | V |
| 812 | 11-13 | a2c5a833 | The usability is the doorway for longevity... make it really easy for the first let's pick 5 controller queue elements to be saved | ui | V2/Combine | V |
| 813 | 11-13 | a2c5a833 | clean version and then a controller overlay version... button... flashing gently, not bright blinking red lights | ui | V2/Combine | V |
| 814 | 11-13 | a2c5a833 | do a quick jump to where my hand position is... We don't want to take too many things away and automate for the DJ too far. | decision | V2/Combine | V |
| 815 | 11-13 | a2c5a833 | Trellis is a good name for the controller queues. But I'm going to still call them controller queues | decision | V2/Combine | V |
| 816 | 11-13 | a2c5a833 | DB2 EQs, lows, mids, highs, volume are on the mixer and not recorded or sent back as MIDI | constraint | V2/Combine | V |
| 817 | 11-13 | a2c5a833 | Once the knob has not moved for 1 bar, then the overlay takes back control. On the next bar line. | decision | V2/Combine | V |
| 818 | 11-13 | a2c5a833 | Yes, those five are good for the first version. | decision | V2/Combine | V |
| 819 | 11-13 | a2c5a833 | Recorded loops are also saved with an overlay. So they can be edited again | feature | V2/Combine | V |
| 820 | 11-13 | a2c5a833 | I don't need the license query emails drafted. I've already sent them off. | process | V2/Combine | U |
| 821 | 11-13 | a2c5a833 | pin the setup and not have it update or move... go back to that setup... option of updating the engine and leaving the user interface tools. | feature | V2/Combine | V |
| 822 | 11-13 | a2c5a833 | signing should be there. But also give the option of bringing your own tools in case they're not signed... use it at your own peril | decision | V2/Combine | V |
| 823 | 11-13 | a2c5a833 | keep the stamping half secret so that only in-house products can be marked with badge. But the limitation stops there... no limitation of fu | decision | V2/Combine | V |
| 824 | 11-13 | a2c5a833 | Who owns the overlay in a fight between Deck A and Deck B?... it will probably be the one that's playing | decision | V2/Combine | V |
| 825 | 11-13 | a2c5a833 | deck attributed filters rather than global filters | feature | V2/Combine | V |
| 826 | 11-13 | a2c5a833 | Serato and Pioneer being licensed and only accepting hardware... I dont think we need to create plugins for them | decision | V2/Combine | V |
| 827 | 11-13 | a2c5a833 | i prefer the hidden deck slot. | decision | V2/Combine | V |
| 828 | 11-13 | a2c5a833 | a button on the deck that would then change the visual the deck to incorporate the effects, the Trellis effects... toggle off that overlay | ui | V2/Combine | V |
| 829 | 11-13 | a2c5a833 | ability to write scripts, add scripts... How does Mix do that, and how can we incorporate it | product-idea | V2/Combine | V |
| 830 | 11-13 | a2c5a833 | the best coding tool or language... fast, effective, efficient... lightweight... easily readable | constraint | V2/Combine | U |
| 831 | 11-13 | a2c5a833 | people have been writing scripts in other tools, we would like to be able to transport it into this suite | feature | V2/Combine | P requirements\\BACKLOG.md:227 |
| 832 | 11-13 | a2c5a833 | an API across this tool set or an MCP server for added flexibility and interactivity. | product-idea | V2/Combine | V |
| 833 | 11-13 | a2c5a833 | Is the API needed if I have an MCP server? / Yep, proceed as recommended. | decision | V2/Combine | P requirements\\BACKLOG-v2.md:159 |
| 834 | 11-13 | c73d39a4 | The V2.0 Planning session can plan, and ill instruct it to do so. But you only work on v1 for now. | process | V2/Combine | V |
| 835 | 11-13 | aac93272 | review all of the visuals and make sure that anything with Harvester as the base really does align precisely to the look and feel | ui | V2/Combine | V |
| 836 | 11-13 | aac93272 | continue the visual cues, the user experience, the size of the buttons, the size of the text, as precisely as we can across all of the diffe | ui/ethos | V2/Combine | V |
| 837 | 11-13 | a2c5a833 | deep dive on user interface and bring it up to 100 % | ui/process | V2/Combine | P requirements\\BACKLOG-v2.md:18 |
| 838 | 11-13 | a2c5a833 | I need to put the visual design aside for now and decide closer to build time | decision | V2/Combine | V |
| 839 | 11-13 | a2c5a833 | trellis works in v2. and eveything else is in v3. research for V3 would occur after v2 is published. | decision | V2/Combine | V |
| 840 | 11-13 | a2c5a833 | primarily focused on research, strategy, planning, requirements, packaging and coordinating V2.0 delivery... run multiple subagents | process | V2/Combine | V |
| 841 | 11-15 | 69393020 | should they be all bundled up as one application under version 2 and version 3, or... individual and separate discrete product lines | decision | V2/Combine | U |
| 842 | 11-15 | 69393020 | Combine hub needs a different name. Perhaps the combine installer. | decision | V2/Combine | V |
| 843 | 11-15 | 69393020 | Call it the combine package manager and use it as such. | decision | V2/Combine | V |
| 844 | 11-15 | 69393020 | Keep asking me questions so we can ensure that we develop this plan effectively. | process | V2/Combine | V |
| 845 | 11-15 | 69393020 | the synthesizer being able to run on its own with its own VSTs and plugins... generate its own MIDI code | product-idea | V2/Combine | V |
| 846 | 11-15 | 69393020 | Yes, 2.x private | decision | V2/Combine | V |
| 847 | 11-15 | a2c5a833 | I want to REA this app. And develop it as part of the suite (NI Massive X); then "Forget it for now" | product-idea | V2/Combine | P requirements\\BACKLOG.md:194 |
| 848 | 11-15 | d73e73e1 | develop a product roadmap for the multiple products in the suite and not have various versions bifurcating each other | decision | V2/Combine | V |
| 849 | 11-15 | a2c5a833 | look at version 1 chat and the version 3 chat to ensure that we're all aligned on the product strategy, the version strategy | process | V2/Combine | P requirements\\BACKLOG.md:204 |
| 850 | 11-15 | d73e73e1 | one tranche for Harvester development, one tranche for the combined Pro suite, and then other tranches for any other tools | decision | V2/Combine | V |
| 851 | 11-15 | d73e73e1 | Combine Pro becoming the suite's name, yes, not a version. Harvester 2 is Harvester on Combine Engine. Harvester 3 is Harvester with session | decision | V2/Combine | V |
| 852 | 11-15 | a2c5a833 | Harvester 2 on the workbench when... architecture is sound, communication protocols are decided... They will go on the bench together (with  | decision | V2/Combine | U |
| 853 | 11-15 | a2c5a833 | put back... an evaluation process... efficient, effective, value for money or time. I need a decision recommendation tree | process | V2/Combine | P requirements\\BACKLOG.md:239 |
| 854 | 11-15 | a2c5a833 | Yep, let's make this the V2 planning and strategy chat. | process | V2/Combine | V |
| 855 | 11-15 | a2c5a833 | advice on whether we should go back and use the REA tool to extract any further code... If it's a resounding yes, then proceed. | process | V2/Combine | P requirements\\BACKLOG.md:163 |
| 856 | 11-15 | a2c5a833 | Don't be lazy... I want the best of breed. ...in-house code should be the primary; NI/Traktor core code put on the pipeline | ethos | V2/Combine | P requirements\\BACKLOG.md:163 |
| 857 | 11-15 | a2c5a833 | I accept the bench, gate and handover to Harvest 2 as written. | decision | V2/Combine | V |
| 858 | 11-15 | a2c5a833 | Harvesta 2 bench-gate decisions. i agree with 1, 2 and 3... agree with 4... for 5. i accept (a), (b) and (c) | decision | V2/Combine | V |
| 859 | 11-16 | e13b35e0 | is there another native instruments app ie machine? for onstage live performance for beats or synths.. that i can download ? | product-idea | V2/Combine | V |
| 860 | 11-16 | e13b35e0 | could = should. (incorporate into this project) | process | V2/Combine | P requirements\\BACKLOG-v2.md:127 |
| 861 | 11-16 | e13b35e0 | if some of the code in the CDJ 3K emulator are far more elegant... I would recommend that we incorporate them | ethos | V2/Combine | V |
| 862 | 11-16 | e13b35e0 | for features from other tools, send the advice to the planning chats to run REA on the codebase | process | V2/Combine | V |
| 863 | 11-16 | a2c5a833 | 1.1 and 1.2 versus the version 2 bench... you choose. | decision | V2/Combine | P requirements\\BACKLOG.md:240 |
| 864 | 11-18 | 69393020 | "synth - bloom. sampler - forage." | decision | V2/Combine | V |
| 865 | 11-19 | a2c5a833 | "create modules sampler synth using it, uplift the loop recorder and stem in harvesta and also provide the full tool as a combine product" ( | product-idea | V2/Combine | V |
| 866 | 11-19 | a2c5a833 | "We have permission to integrate studio code... this could be the candidate for forage?" | decision | V2/Combine | V |
| 867 | 11-19 | a2c5a833 | "Forage and the full studio product will be the same thing... Bloom will be a completely different thing... don't generate anything from Ser | decision | V2/Combine | V |
| 868 | 11-19 | a2c5a833 | "incorporate machine-style Groovebox... under the Forage product." ; "We also need to get a copy of NI machine" | product-idea | V2/Combine | V |
| 869 | 11-23 | e13b35e0 | "drop this research activity, pass it to v2.0 and go to sleep." | process | V2/Combine | P requirements\\BACKLOG.md:107 |
| 870 | 11-23 | e13b35e0 | "we dont want to build anything that we dont need to" ; "id like a version of machine for later use in combine" | ethos/product-idea | V2/Combine | P requirements\\BACKLOG.md:151 |
| 871 | 11-13 | a2c5a833 | the side laptop is the core and is the audio engine... the user interface for the audio engine is a mixing desk | product-idea | V3 | V |
| 872 | 11-13 | a2c5a833 | We need to assume that doing any live performance... will be cabled in on a wired switch, on a wired network. | constraint | V3 | V |
| 873 | 11-13 | a2c5a833 | 2 or 3 instances... each DJ on own laptop, own mixer, controller, synced to one clock and one audio output on the audio engine | product-idea | V3 | P requirements\\MODULES-v2.md:40 |
| 874 | 11-13 | a2c5a833 | I think we should do 2 people on the 1 laptop, and then do the 3GG setup as the next test. | decision | V3 | V |
| 875 | 11-13 | a2c5a833 | a little window that can pop up saying master controls... directly connected and synced across all laptops | feature | V3 | V |
| 876 | 11-13 | a2c5a833 | it's the DJ's responsibility to bring themselves into the mix or out. | decision | V3 | V |
| 877 | 11-13 | a2c5a833 | My laptops only | constraint | V3 | V |
| 878 | 11-13 | a2c5a833 | one of the three laptops can be the core... one of the channels would be to the PA system or to the core for a mix | product-idea | V3 | V |
| 879 | 11-13 | a2c5a833 | an easy way to pick, select, configure really quickly before the gig actually occurs. | ui | V3 | V |
| 880 | 11-13 | a2c5a833 | We need to accept the risk of my laptop stopping or the single laptop dying unless it becomes a extreme risk. | decision | V3 | V |
| 881 | 11-13 | c73d39a4 | version 2 may need to be split into version 2 and version 3, with version 2... single laptop, single user, with version 3 being multi-laptop | decision | V3 | V |
| 882 | 11-13 | a2c5a833 | an underlayer that catches the signal (Ableton) and syncs it back to the core engine... intermediate app | product-idea | V3 | P requirements\\BACKLOG-v3.md:45 |
| 883 | 11-13 | a2c5a833 | The bridge research and the bridge work will have to wait for another version, possibly version 3. | decision | V3 | V |
| 884 | 11-13 | a2c5a833 | focus on the technical development... become the oracle the designer and the technical strategist... the one combined backbone tool that rul | ethos | V3 | P requirements\\TECH-STRATEGY.md:5 |
| 885 | 11-13 | a2c5a833 | the aim of Combine Pro would be to bridge the gap between DJ queuing... DJing music production and mastering in a live state | ethos | V3 | V |
| 886 | 11-13 | a2c5a833 | performance capture could be applied to not just the song or one deck... a single element, a block, a module, the whole thing | product-idea | V3 | P requirements\\BACKLOG-v3.md:46 |
| 887 | 11-13 | a2c5a833 | would we need a performance capture editor... maybe like a Horizon 3 element | product-idea | V3 | P requirements\\BACKLOG.md:229 |
| 888 | 11-13 | 69393020 | this is now the primary (only) planning, strategy and research chat for v3.0 and beyond. | process | V3 | V |
| 889 | 11-13 | c73d39a4 | ensure v3.0 does not deploy until v1/v2 is completed. | constraint | V3 | V |
| 890 | 11-15 | a2c5a833 | Yes, two-way in v3 | decision | V3 | V |
| 891 | 11-16 | e13b35e0 | review the possibilities / opportunities of this project (cdj3k-emu) | product-idea | V3 | P requirements\\BACKLOG.md:186 |
| 892 | 11-16 | e13b35e0 | download the 'CDJ-3000 firmware file'... CDJ emulated application... both connect to the combine engine, time synced together | product-idea | V3 | P requirements\\BACKLOG.md:102 |
| 893 | 11-16 | e13b35e0 | I am interested in moving harvesta and the whole combine suite 'online', making it all browser based. | product-idea | V3 | U |
| 894 | 11-16 | e13b35e0 | I think limitations of web browser applications is too limiting. ...bring it back down to our original strategy. | decision | V3 | V |
| 895 | 11-17 | e13b35e0 | Harvesta light on Samsung dex? (flight of fancy; phone app preferred) | product-idea | V3 | U |
