# Harvesta 1.2 queue (planning, 30 Nov 2026)

Source: BACKLOG.md rows with release 1.2 and status APPROVED (user decisions 26-28 Nov, relayed by Strategy). Order and DEV slots are set by Strategy; at most 3 DEVs working at once. Status is as recorded in BACKLOG; nothing here is verified in git.

## In progress (first three)

| Order | Row | Text | DEV | Status |
|---|---|---|---|---|
| 1 | HV-237 | DJ power mode: lid and USB behaviour (charger side only) | DEV4 | DONE at 3604b22b (hv237-dj-lid-usb, merged with main bd37bdfd); suite 1458/0/78 twice |
| 2 | HV-281 | "Your controllers" becomes a table | DEV1 | DONE at b888a43d (hv281-controllers-table, option B; suite 1453/0/78 twice); OPEN: driver-version read with a real X1 at his next Yoga sitting (check, not gate) |
| 3 | HV-288 | NightOwl-style vinyl skin: phase 1 (skin 3, 2 records) and phase 2 (approved Vinyl mode mixer, a8f09241) | DEV2 | PHASE 2 DONE at bccdab97 on hv288-vinyl-skin3 (unpushed in the app repo when reported); suite 1470/0/78 twice. OPEN: no audio listening test; not on the Yoga; record views wait for the user; 4-record mode has no Preferences switch yet |

## Waiting

| Row | Waits for |
|---|---|
| HV-282, HV-283, HV-284, HV-285, HV-286 | HV-281 (controllers table) |
| HV-289 | HV-281 and HV-288 |
| HV-305 | Next free DEV after HV-237, HV-281 and HV-288 (Strategy, 30 Nov) |
| HV-293 | Design to agree the exact Enhance layout first |
| HV-288 phases 2 to 5 | HV-288 phase 1 accepted |

## Not in the queue

Proposed only, no user approval for 1.2: HV-235, 236, 238, 239, 241, 242, 249, 250b, 253, 254b, 256, 270, 271, 273, 295, 297, 298.


## Curator items for the release gate

- HV-282 (open before release): verify the 19 maker page URLs in app/src/driver_links.rs live (root download or support pages, not verified); no entry has a direct file yet, so the download path is tested but unused. Engine accepted at 2ab69e15 (hv281-controllers-table, Packaging relay 30 Nov). UI design with Design Studio.
- HV-282: DONE at aa3dce73 (hv281-controllers-table, unpushed in the app repo when reported); suite 1462/0/78 twice; 21 driver entries incl. X1 MK1 and Xone:DB2 (final figure, Strategy checked aa3dce73 in git 30 Nov; the earlier 19 was before the X1, DB2 and Behringer changes). OPEN before release: verify URLs live; direct files later.
- HV-283: DONE at aa3dce73 (same branch); suite 1462/0/78 twice. OPEN: table labels S1/S2/S3, U1/U2/U3 with the user (board XsoBasZ16SFH6hRuTv1cKv).
- HV-305: DONE and ACCEPTED at 31e83403 (hv305-test-stability, tests only; Packaging relay 30 Nov). hv156 render clock frozen (library::header_clock, FROZEN_CLOCK in render_with), limit kept at 100. Breaker test: up to 30 attempts to hold up a worker, else a clear failure at engine.rs:3319. About 23 unexplained one-off plus or minus 1-level pixel differences in the first diagnostic, not seen in 8 rounds after the freeze. Stress 20/20 alone and under load for both tests; suite 1462/0/78 twice (Strategy relay 30 Nov).
- HV-283: DONE on hv283-ui at ec9bc67c, user-approved; 1463/0/78 twice alone (Strategy relay 30 Nov).
- HV-288 clean-up (DEV2, hv288-vinyl-skin3): the Vinyl tone arm is dropped; the records keep the yellow triangle needle.
- HV-285: DESIGN ACCEPTED, queued (user, 30 Nov, "ill go with your recommendation"; board S1xH8JeutSmB8V3dsqgCcE). Build for the next free DEV; the user checks a real app render first. Images rule settled earlier (user, "HV-285. both.") (user, 30 Nov, "HV-285. both."): his own images (scaled only) and makers' official product images. Queued for the next free DEV; design first, Design Studio board on the Harvesta look before build.
- HV-286b CLOSED, no code (Strategy decision via Packaging relay, 30 Nov): Traktor parity for the X1 is kept. The four pairs already exist (A+B, C+D, A+C, B+D), and the user's X1 units are A+C and B+D. Evidence: DEV2 finding in x1.rs (first and second unit's decks persisted; Swap and Restore present). The new deck-assignment picker (user's W/C/N choice pending) applies to generic MIDI controllers only.
- HV-286: GENERIC MIDI deck_map DONE at bc62746f (1466/0/78 twice). PICKER DECIDED (ROADMAP cd7e36c, user "W2. C1. N2."): own Decks column in the controllers table with a small drop-down per row; four per-deck drop-downs defaulting A->A, B->B, C->C, D->D, unused decks dimmed; default stays visible and a change is marked. BUILD through the single queue on bc62746f, board 6PeZWTmCrAACwa7ybSBprG.
- HV-286b: closed with no code; the X1 keeps Traktor's four deck pairs (A+B, C+D, A+C, B+D) in Preferences > Traktor X1, for parity (Strategy, 30 Nov).
- HV-288: TONE ARM REMOVED at f6dc2658 (1470/0/78 twice) (Strategy relay 30 Nov).
- HV-285: FIRST RENDER DONE (693715a7), with the user; behaviour wiring in progress on DEV2 (Strategy relay 30 Nov).
## Integration branch integ-1.2 (Strategy relay 30 Nov)

- integ-1.2 is LOCAL and UNPUSHED at 17e6e66e, off released main bd37bdfd.
- Merged: HV-237; HV-281, HV-282, HV-283 (engine plus UI); HV-305; HV-288 phase 2 plus the tone arm removal; HV-286.
- Passed 1493/0/78 twice.
- All further 1.2 work starts from integ-1.2. HV-285 merges next.
- HV-284 PROCEED (user, via Strategy, ROADMAP af9d183). S4 MK3 and S2 MK3 REMOVED (user, 2 Dec, "S4/S2 MK3 controller support, skip"). Order: DDJ-REV1, Inpulse 300, Inpulse 500, DDJ-SB3, Mixtrack Platinum FX, DJ-505, MC7000, Mixon 4, Prime GO, Beatmix 4 MK2, AMX, Rane Performer, CMD Studio 4a. Split of the 13 to be restated by Packaging. Official maker MIDI downloads approved (official sites only, read-only, logged with URL and hash, out of git).
- HV-289 DONE: ACCEPTED at 2a658f34 (integ-1.2, fast-forwarded; Packaging relay, Strategy).
- HV-289 DESIGN APPROVED 2 Dec (user, via Strategy): Rig board GHSzThEjakcNLbQXewEs8g approved; READY TO BUILD, Packaging to queue.
- HV-289 SCOPE (ROADMAP d08c658, via Packaging): Layout Manager is V1; Skin and Mapping as list columns and two drop-downs under the buttons (board GHSzThEjakcNLbQXewEs8g). BUILD NOW: list and Skin column, reusing a2e6eb3c, through the single queue. MAPPING COLUMN DECIDED (ROADMAP db3c918, option A): the whole rig as one entry; quick copy, add a component, revert to the original rig; each rig has its own preferred views. Verbatim words in the HV-289 row.
- HV-289: DATA SIDE DONE at a2e6eb3c on hv289-setups, accepted; merged into integ-1.2 with two suites queued (Packaging relay 30 Nov). DIRECTION CHANGED 1 Dec (user, via Strategy, ROADMAP 3200c17): setups merge into the Layout Manager, with an optional skin and mapping per personal layout and no separate setup list or picker. The A/B/C board (EVgE975JYyH1JG8KZR7XDV) is SUPERSEDED. Design Studio is drawing it; no build before the user approves the look; a2e6eb3c data code reused at build start; HV-226 lined up.

## 1.2 RC scope (Strategy, 3 Dec 2026, ROADMAP 9e9144e)

Target: Harvesta 1.2 RC on integ-1.2 (at 2a658f34). The user judges the look and listening items in the RC itself.

IN the RC:
- HV-281, HV-282, HV-283
- HV-284, except the learning-only makers with no source: Mixon 4, Prime GO, AMX, Rane Performer
- HV-285 (being merged now)
- HV-286, HV-231, HV-237, HV-305, HV-289

OUT of the RC, with no curated board:
- HV-288 phases 3 to 5
- HV-293
- HV-226
