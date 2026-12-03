# Trace audit: open items to decide (29 Nov 2026)

Short, decision-ready list from the independent trace audit. Full evidence and the 895-row trace table: `trace-audit-2026-11-29.md` (same folder). Only genuinely open items are here; anything confirmed delivered or superseded by his own later words is left out (summary at the end). Items are marked, not decided.

Marker: **[1.1.2?]** = looks like a 1.1.2 candidate (small, Harvesta, behaviour he already asked for that was not delivered, or delivered differently). The user chooses.

## Counts

Open items: **22** (product and records 17, process 5). Each id is counted once.

| Type | Count | Items |
|---|---|---|
| Asked; row exists but not built or delivered differently | 3 | TA-01, TA-02, TA-03 |
| Asked; no row, or no record of his answer | 10 | TA-04, TA-05, TA-06, TA-08, TA-09, TA-10, TA-11, TA-12, TA-13, TA-14 |
| Row or deliverable differs from his words | 1 | TA-07 |
| Check not finished | 1 | TA-16 |
| Record edit or attribution note | 2 | TA-15, TA-22 |
| Process (how asks are logged and relayed) | 5 | TA-17 to TA-21 |

| Product | Count | Items |
|---|---|---|
| Harvesta 1.1.2 candidates | 5 | TA-01 to TA-05 |
| Release page and ideas (Harvesta, later) | 3 | TA-06, TA-07, TA-08 |
| Crate and V2 | 4 | TA-09, TA-10, TA-12, TA-13 |
| Records, any product | 5 | TA-11, TA-14, TA-15, TA-16, TA-22 |
| Process | 5 | TA-17 to TA-21 |

## Product gaps

**TA-01 [1.1.2?] "Harvesta PRO" still in 1.1.1.** His words, 18 Nov: "2. drop." Row HV-187 said released in 1.1.0; v1.1.1 (92454913) still has it in the crash report header, DJ power mode restore file, health log start, exe name and version info, install PRODUCT_NAME, exported collection XML and harvesta_pro.exe. Row now exists: **HV-300** (reopened). Open: whether the exported XML names stay for import compatibility, and whether the exe rename (with updater continuity) is in 1.1.2. Harvesta.

**TA-02 [1.1.2?] Black cmd window on all laptops.** His words, 16 Nov: "a black 'cmd' window constantly appears and wont close down." No row until now; **HV-301** (proposed, not built). Harvesta.

**TA-03 [1.1.2?] Channel LEDs stay lit when the fader is down, and a rule conflict.** His words, 28 Nov: "When I bring the channel fader down, I'm still showing the LEDs lighting all the way to the top." **HV-302** (new, not built) wants the LEDs to fall with the fader in both meter modes. **HV-292** sets the default meter to pre-fader, and a pre-fader meter does not fall with the fader. The two rows conflict; he needs to say which the default LEDs should follow. Harvesta.

**TA-04 [1.1.2?] CUE/MIX knob bug report, no row.** His words, 8 Nov: "issues with CUEing on the mixer. turn the dial for CUE<>MIX and isolate one or the other, or blend the two." A CUE MIX knob exists at v1.1.1 (ui_main.rs:674, engine.rs:3000) but no row records his report or a test of full cue, full master and blend. HV-016 only mentions "cue/balance". Open: confirm with a test, or add a one-line note. Harvesta.

**TA-05 [1.1.2?] "Forget the Truant song" not recorded.** His words, 8 Nov: "forget the truant song. its not important." HV-049 still reads "relink or drop it (the user's call)". Record his answer. No music file touched. Harvesta.

**TA-06 Release-page tone rule not recorded.** His words, 16 Nov: reference the rekordbox and Traktor product pages, "same language tone, using the same phrases". The page was delivered (planning release-page README) but no row or decision line states the rule. Release page.

**TA-07 Release-page feature table drifted from his three columns.** His words, 16 Nov: table of all features, 3 columns: beyond Traktor; from Mixxx, Pioneer, rekordbox, Serato; AI, scripting, MCP server. Delivered columns are Perform / Prepare and organise / Connect, control and extend; Luau scripting appears; no MCP or AI entry. Open: is the regrouped table acceptable. Release page.

**TA-08 thedjtoolbox ideas not tracked.** His words: "what can we borrow from thedjtoolbox... stems processing? anything?" 13 ideas are only in the research note; only the stems idea reached HV-142 and IDEAS-REGISTER. Others (for example Pocket Crates, mastering advisor, spectral repeat finder, clean-preview stem swap) are untracked. He asked what to borrow, so an answer in the register is missing. Feature Lab / ideas.

**TA-09 Photon "Option 2" decision not in a row (Crate, stems).** His words, 22 Nov: fastest model for live stem decode, and "long term stems integrate Photon into the crate tool." HV-191 covers fast live plus best-quality prep separators; the specific "Photon in Crate for long-term stems" decision is not written in HV-191 or V2-074. Note the blocker: Photon models load only in iZotope's own app. Crate / stems.

**TA-10 StemWave and ScratchWave ideas never logged.** His words, 22 Nov: "ingest, analyse, validate then recommend" for StemWave-Extract and ScratchWave; "add the waveforms as options in harvesta"; use the stem tool in Crate for prep. He later said (23 Nov) to drop that research and pass it to v2.0. No row or IR entry names either app. Open: log as parked ideas with his "drop" noted. Crate / V2.

**TA-12 Taktix workstreams 1 and 2 have no V2 rows (Crate).** His words, 28 Nov: "section detection and named queues... first beat, first drop, first breakdown... auto queue and make it mixable." Decision recorded in ROADMAP; ideas IR-211, IR-224, IR-232 are "documented" only; no build-ready V2 row or acceptance test. Crate.

**TA-13 Crate Enhance and "DJ edit" has no V2 row.** His words, 28 Nov: "re-engineering, remastering... saved as the DJ edit going forward." ROADMAP says refined in Crate and becomes the DJ edit; IR-210 and IR-214 documented only; HV-293 covers only the Harvesta tab. Crate.

**TA-14 Unclear ask: "no AI, a guestimate preset or some options."** His words, 3 Nov (early Craft Anything build prompt): "for our situation we dont need AI. Im happy with a guestimate preset or some options". The feature is not named in his message and no planning file records it. Ask him which feature he meant, or close as no action. Harvesta.

**TA-16 Two checks not finished.** (a) His 13 Nov list ("if not required, cancel it ... (3) close (4) sure (5) yes proceed"): only item (2) matched to HV-039 by inference; items 3 to 5 not checked. (b) "Is that the best CDJ-3000 emulator? any other repos worth looking at?": the research note names no alternative repos, so the question may be unanswered. Both small.

**TA-15 Records: HV-279 stale text.** HV-279 still carries "1.1.1 tip 92454913, not published" beside "published v1.1.1". Edit only (V1+ REQ fixed the other status lags in 57a90fc).

## Records and attribution (any product)

**TA-11 SooperLooper permission not recorded.** His words, 24 Nov: "Yes to both. I also permit you downloading to Inspect/use the code." The download and study happened (shallow clone, commit c5e22ce7; ideas became HV-203 to HV-210) but the permission is in no ROADMAP, BACKLOG or memory line, and "both" names no options in the record.

**TA-22 Quotes now traced (note, no decision).** Of 60 quotes first flagged as untraceable: 25 are his, found in his test sheets and typed messages; 28 were Claude or Strategy wording inside quote marks (decisions are his, wording is not); 2 are relayed only (BACKLOG 216, the "plays the full mix at once, its stems are made straight away" rule, called his "15 Nov rule" by V1+ and V2.0 REQ on 17 Nov, no typed original); 5 are unsourced (BACKLOG-v2 102, 104, 114 and BACKLOG-v3 46: first written by Claude in the 13 Nov planning conversation with his friend and attributed to him; no typed original). V2.0 REQ already flagged five in commit 055d99d. Decision for him: confirm the "plays the full mix at once" rule is his, and whether the five 13 Nov lines were his friend's or his own.

## Process gaps (fixed in how we log and relay, not in the product)

**TA-17 Relayed sitting notes lose their source.** Many quotes in BACKLOG reached the rows through Packaging and Strategy relays of his test sheets. Rows say "verbatim" without saying where the words live (sheet file, date). Open: a one-line source tag on each such quote.

**TA-18 Quote marks used for non-quotes.** 28 of the 60 flagged quotes were questions, proposed app text or Claude's numbered summaries inside quote marks beside his name. Open: one convention (his typed words in quotes; summaries marked "his meaning, not verbatim", which BACKLOG already does for HV-258 to 269).

**TA-19 Reported symptoms stored as "verification" or layout rows.** HV-247 recorded his cmd-window report as "not a reported symptom"; the fader-LED report was filed under a mixer layout decision. Open: a bug report he types gets its own row with his words, before any related row.

**TA-20 Done status not tied to a commit or tag.** HV-187 was marked released with items still missing; BACKLOG status lagged the 1.1.1 tag. Open: a "released" status names the tag and the commit it was checked at.

**TA-21 Commit message cites the wrong row id.** Tip 92454913 is titled HV-277; the row is HV-279. Open: ids are checked against BACKLOG before a commit message is written (the commit itself cannot change; both rows now note it).

## Not open (checked; for the record)

- Confirmed covered by an existing row: 57 of the 94 unconfirmed asks (examples: DB2 driver, wizard dependencies, Beat normalisation V2-037, the one-library-per-laptop Crate rule).
- Superseded by his own later words: 12 (own repository; licences to buy; vinyl mode skin work dropped 18 Nov; browser-based suite; Spotify; "everything from 1 to 14" answered per gap on 27 Nov; JPG to vector and Illustrator replaced by "use mine"; signing "for now follow Artcraft's lead"; autocompact asked then "ok disregard"; NightOwl drop-in refined to a conversion tool).
- Acknowledgements, not requirements: 13.
- Dropped from scope by the user on 29 Nov: MWBlite (14 asks), Samsung DeX phone app (later).
