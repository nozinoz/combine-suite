# HV-194 desk part: Preferences sweep against Traktor Pro 4.4.1, and a simpler add-controller flow (mockup)

Date: 2026-11-23. Author: DEV3 (desk work only: no code changed, nothing built, no Yoga run).
Harvesta code read: `origin/v1.1-integration` at 50a71b45 (`app/src/ui_settings.rs`, `ui_prefs2.rs`, `ui_controller.rs`, `ui_x1map.rs`, `ui_main.rs`).
Traktor side: the HV-078 audit (`reference/parity/prefs-audit.md`, 8 Nov, 188 item rows from the user's own Traktor 4.4.1 captures and the manual) plus the manual's Controller Manager text (lines 5441-5600). The installed Traktor was not opened.

What this is and is not: the 188-row table of HV-078 is the page-by-page list; it is NOT redone here. This file (1) re-checks every row HV-078 marked missing / not built / greyed against the 1.1 code, (2) lists every greyed or inert item that exists in 1.1 now with where it lives, (3) proposes what to do with each, and (4) reviews the add-controller flow and mocks a simpler one. Not done: HV-194 item (5), the Yoga frame captures (not part of this desk task). The rows that HV-078 marked "same" or "different" were not re-verified one by one; only the greyed/missing set was.

## 1. Result in numbers (1.1 code)

Greyed or inert controls found in code: 27 places (list in section 2). Pages that are placeholders: 5 (External Sync, Timecode Setup, Remix Decks, Streaming, Broadcasting), all greyed. Two items now have a stale reason (they say "not available yet" but the feature exists in 1.1): Stem Files Location and Save created Loops and Samples.
Already closed since HV-078 (verified in code): the layout eye icons exist (`EYE_LAYOUT`, `EYE_SHARED`), the greyed tooltips for Remix, Streaming, Broadcasting now say why (`not_in_harvesta`), Written to File Tags is shown (greyed, with the HV-050 reason).

## 2. Every greyed or inert item at 50a71b45

Status: GREY = visible and not clickable. Reason: does it say why on hover (the user's rule: no unexplained greyed items). Proposed action: MAKE IT WORK (M), REMOVE (R), KEEP WITH PLAIN REASON AND RELEASE (K).

| # | Page / place | Item | Reason shown today | Proposed |
|---|---|---|---|---|
| 1 | Input Routing (ui_prefs2 466) | Input Deck A-D: "- not connected -" | generic "Not available yet" | M if an input-per-deck feature is wanted (needs timecode or line-in decks); else K: "Harvesta has no line-in decks; use Input Aux" |
| 2 | Input Routing | Input FX Send (Ext) | generic | K: send effects are not built (same cause as 5, 21) |
| 3 | Output Routing | Output FX Return | silent, listed | K with the same reason as 5 |
| 4 | External Sync | External Clock Source LINK / EXT, Enable MIDI Clock | generic | M later (Link and MIDI clock are a real feature), K for 1.1 with release named |
| 5 | Effects | routing "Send" (ui_settings 2517, ui_main 272, 361) | generic | M or K: send routing is the missing feature behind 2, 3, 21 |
| 6 | Timecode Setup | four scopes, Track Start Position, 7 check boxes | generic | K: no timecode control in Harvesta (state it once on the page, not on 10 tooltips) |
| 7 | Decks Layout (1745, 1747) | Platter / Scope x4 | "scratch control is not part of Harvesta PRO" | K (same cause as 6) |
| 8 | Decks Layout (1573) | Remix Decks can be Tempo Master | generic | K (no Remix Decks) |
| 9 | Decks Layout (1899) | Stripe View Fit "Record" | generic | M (small: Record vs Track fit of the stripe) or R |
| 10 | Decks Layout | Overview Stripe Cue Point / Grid Marker Visibility (HV-078 row; fixed list `STRIPE_CUE_CHOICES` exists, check at Yoga whether live) | unchecked | verify on the Yoga |
| 11 | Remix Decks | 8 check boxes | "planned for a later version" | K with release (HV-020, unscheduled): say which release or say "not planned" |
| 12 | Streaming | Beatport / Beatsource buttons, status | reason shown | K (offline gig laptop) |
| 13 | Broadcasting | proxy, server, metadata fields (7 greyed places) | reason shown | M: HV-160 builds it; until then K with "comes with HV-160's release" |
| 14 | Global Settings (ui_prefs2 99) | Match to connected NI hardware mixers (ticked, greyed) | generic | R: Harvesta has no NI mixers; or K |
| 15 | Global Settings (286) | Fullscreen Resolution "Desktop" | generic | R (no mode switching) or K |
| 16 | Global Settings (327) | "Yes, enable usage data tracking" radio | generic | K: Harvesta sends nothing; say so in words, not a dead radio |
| 17 | Mix Recorder (2074) | Rec. Latency slider | generic | M (small) or R: compensation of the record path; decide with HV-126 |
| 18 | File Management (2118) | Save created Loops and Samples automatically | generic; **STALE**: a Loop Recorder exists | fix wording; M if the recorder can save automatically |
| 19 | File Management (2203-2206) | Remix Sets Dir, ... , Default Dir | generic | K with item 11 |
| 20 | Analyze Options (2371) | Written to File Tags: Open Key (the choice list, greyed) | HV-050 reason shown | K (user rule: no tag writes) |
| 21 | Analyze Options (2400-2403) | Stem Files Location, ..., Default Dir | generic; **STALE**: stems exist (HV-081) | M: the stems folder is a real path, make the box and buttons live |
| 22 | Controller Manager (ui_controller 1085) | "Computer keyboard" button for a keyboard mapping | reason shown | fine |
| 23 | Controller Manager (ui_x1map 402) | Enable MIDI mode via Shift+Hotcue | reason shown | fine |
| 24 | Mixer / master (ui_master 781) | one disabled block (not read in detail) | unchecked | verify |
| 25 | Output Routing (1306) | "Its own mixer channel (no free output pair on this card)" | reason in the label | fine |

Of the 25, no tooltip of the "generic" kind (`NOT_YET` = "Not available yet in Harvesta PRO") gives a release. The user's rule wants a plain reason and the release it comes in, so: replace `NOT_YET` by a per-item reason string, and put one sentence at the top of each placeholder page instead of repeating it on every control.

## 3. Missing Traktor 4 items (not shown at all)

Re-checked against 1.1 code by searching the source for the Traktor label.

| Item | Where in Traktor | In 1.1? | Size to add | Note |
|---|---|---|---|---|
| Loading to Deck > Load as Track text (Shift + drag-drop) | Loading | label present in code (2 hits); behaviour not checked | XS | verify the behaviour |
| Tag writing mode (3 radios) | File Management | absent | deliberate | HV-050; show the radios greyed with the reason, to match Traktor's page |
| Beatport Search > Results Retrieved | Browser Details | present as a label | XS | only meaningful with Beatport; K |
| Pioneer CDJ-3000 page, Nudging Sensitivity | device page | absent | S | the user has no CDJ; HV-058 / Pioneer rows are released; ask before building |
| Eye icons per page | many pages | built (`EYE_LAYOUT`) | done | |
| Timecode, Remix, External Clock, Streaming, Broadcasting | see section 2 | placeholders | L each | each is a feature, not a setting |
| Advanced Tabs 2x2 | Track Decks | one row in HV-078; HV-078 top gap 6 | S | the X1 habits touch this; re-check |
| Pattern Player effect | Effects | 84 hits in src, so it exists now | verify | |

New BACKLOG rows suggested (no numbers assigned; V1+ REQ owns BACKLOG.md):
1. XS: replace every generic `NOT_YET` tooltip with a per-item reason and release; one banner sentence per placeholder page (items 1-19).
2. XS: the two stale reasons: Stem Files Location (make it live) and Save created Loops and Samples (reword or make live) (items 18, 21).
3. S: decide and remove or keep the dead controls with no future: Match to NI mixers, Fullscreen Resolution, usage-data radio, Rec. Latency (items 14-17).
4. S: Advanced Tabs 2x2 and Stripe View Fit (items 9, section 3).
5. M: External Sync (Link, MIDI clock) when wanted; Effects Send routing and FX Return/Send inputs (items 2-5) as one feature.
6. The simpler add-controller flow (section 4), size M for the first cut.
7. Verification pass on the Yoga with frames (HV-194 item 5), after 1-4.

## 4. Controller Manager: add, map and configure, as a new user sees it

Traktor's way (manual 5452-5500): Device Setup with Device, In-Port, Out-Port, Add..., Edit..., Device Target. Add... lists Generic Keyboard, Generic MIDI, Import, plus every natively supported device by name. Edit... has Edit Comment, Duplicate, Export, Delete, Show Version. All mappings are active at once; In/Out ports default to All.

Harvesta 1.1 today (ui_controller.rs 963-1060): a two-tab switch "Built-in controllers | Keyboard and MIDI"; the Keyboard and MIDI tab has the Traktor-style Device Setup. The Add... menu holds: Generic Keyboard, Generic MIDI, Import..., Import from Traktor (.tsi)..., Guided Set-up..., Built-in controller. Edit... holds Edit Comment, Duplicate, Export..., Export as Traktor .tsi..., Delete, Restore Default Mapping.

What is confusing or over-built (facts from the code, ranked by how likely a new user hits it):
1. The first thing on the page is a tab choice ("Built-in controllers" or "Keyboard and MIDI") that asks the user to know which kind their controller is. Traktor has no such switch.
2. "Built-in controller" in the Add menu does not add anything: it only flips the tab back to the other view (`want_x1` sets `show_keyboard = false`). A new user clicks it expecting a device to appear.
3. "Guided Set-up..." is the right path for an unknown MIDI controller but it is the 5th item of a 6-item menu, next to Import entries, and it opens the first-run guide at the Controllers step instead of an in-place wizard.
4. "Generic MIDI" creates an empty mapping with ports on All Ports; Traktor's manual warns this is the first thing to fix. Nothing in Harvesta says so at that moment.
5. After a plug-in nothing asks "I see a new MIDI device, set it up?" The user must know to open Preferences > Controller Manager > Add.
6. Two Export entries (Export..., Export as Traktor .tsi...) and two Import entries differ by a format name only.
7. The Assignment Table and Mapping Details blocks are shown to a new user even when the mapping is empty.
8. No list of supported controllers by name (Traktor's Add menu lists them). Harvesta has one built-in (Kontrol X1 MK1) and generic paths for the rest (Mixtrack and DDJ notes are in `reference/mappings`).

Proposal (mockup below, text only, for the user's look before any build): one button, "Add a controller", that opens a three-step panel: (1) pick: a list "Detected now" (MIDI ports and USB devices found), "Known controllers" (built-in and bundled mapping files), "Something else" (Guided set-up, Generic MIDI, Keyboard, Import); (2) ports: In and Out pre-filled with the detected port (never All by default), a plain line saying why; (3) test: "Move a control", the live picture lights, then Done. The existing Device Setup stays for editing and for people who know Traktor, and moves under "Advanced". Nothing in the engine changes; it reuses `guided_mapping`, `midi_ins/outs`, `Mapping::generic_midi` and the X1 section.

### Mockup (plain text)

```
Preferences > Controller Manager

 Your controllers
 +------------------------------------------------------------+
 | Kontrol X1 MK1 (A)      connected   [Edit mapping]  [Remove]|
 | Computer keyboard       active      [Edit mapping]          |
 +------------------------------------------------------------+
 [ + Add a controller ]                     [ Advanced (Device Setup) v ]


 Add a controller                                      step 1 of 3
 +------------------------------------------------------------+
 | Found on this computer                                      |
 |   ( ) Numark Mixtrack Pro FX      USB MIDI      known mapping|
 |   ( ) "MIDIIN2 (Unknown Pad)"     USB MIDI      will learn   |
 |                                                              |
 | Known controllers                                            |
 |   ( ) Native Instruments Kontrol X1 MK1                      |
 |   ( ) Numark Mixtrack Pro FX                                 |
 |   ( ) Pioneer DDJ (several)                                  |
 |                                                              |
 | Something else                                               |
 |   ( ) Learn a MIDI controller step by step                   |
 |   ( ) Empty MIDI mapping        ( ) Keyboard mapping         |
 |   ( ) Import a mapping file (.txt or Traktor .tsi)           |
 |                                                  [Cancel] [Next]
 +------------------------------------------------------------+

 step 2 of 3: Ports
 +------------------------------------------------------------+
 | Numark Mixtrack Pro FX                                       |
 |   Input  : [ Mixtrack Pro FX          v ]  (found)           |
 |   Output : [ Mixtrack Pro FX          v ]  (lights)          |
 |   Controls: [ Deck A and B v ]                               |
 | Only this device's own ports are used, so other controllers  |
 | are not disturbed.                                           |
 |                                           [Back] [Next]      |
 +------------------------------------------------------------+

 step 3 of 3: Try it
 +------------------------------------------------------------+
 |  Move or press something on the controller.                  |
 |   [ picture of the layout: the control you touch lights ]    |
 |   Lights test: [ Send lights now ]   (reads only: nothing    |
 |   is sent to a mixer)                                        |
 |                                         [Back] [Done]        |
 +------------------------------------------------------------+
```

Rules the mockup keeps: In/Out ports default to the detected device, never to All Ports; no mixer (DB2) MIDI is ever sent; no images are generated (the "picture" is the existing live device picture drawn by the code from the mapping).

## 5. Limits and open questions

- Section 2 and 3 come from reading the source; none of it was run. Items 10, 24 and the "present" status of Load as Track, Advanced Tabs and Pattern Player need one look on the Yoga (HV-194 item 5).
- Whether the user wants an Add menu entry for each named controller or one wizard is a design choice for the user's look at the mockup.
- Items 3 and 14-17 ask the user: keep dead controls for look-alike with Traktor, or remove them. HV-172's rule keeps Traktor's look; the user's newest message ("no grayed out spaces") wins where they differ, so removal or a plain reason, not a silent grey box.
