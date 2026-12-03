# Harvesta 1.1 stock-take (23 Nov 2026) - V1+ REQ

Checked against BACKLOG.md (planning 5ccb8b3) and the code repo: integration tip v1.1-integration = 2dcb0333 (full suite 1134/0/62, release build with asio,stems). int.7 = 03b0de1b. 1.1 is HELD by the user; scope is now WIDE ("make 1.1 a big one"). Effort and calendar numbers are GUESSES, marked (g). BACKLOG status text for several rows is old (18 Nov); where I checked git I say so.

## 1. Built: state and what finalising needs

"In integration" = the branch tip is an ancestor of 2dcb0333 (checked with git).

| Row | What | State | To finalise | Closes with | Needs user |
|---|---|---|---|---|---|
| HV-186 splash | user's art, capitals | ACCEPTED on int.7 | nothing | done | no |
| HV-172 Preferences tidy | collapsible, search | ACCEPTED on int.7 (57-60 fps) | nothing | done | no |
| HV-165 pre-gig "Fix it for me" | fix with preview, undo | ACCEPTED except wording ("no sound card" shown instead of the real before-state) | text fix on branch v1.1-hv165-wording 7d589328 (DEV5), not yet merged; DEV1 is running the suite | suite read, merge | no |
| HV-178 stems pin | no stall at stem-done | ACCEPTED on int.7 (per-thread poller missing, pass rests on logs) | nothing | done | no |
| HV-145 stem settings | Instant/Wait, formats | ACCEPTED on int.7 | nothing | done | no |
| HV-173 stems upgrade later | redo at Full | ACCEPTED 18 Nov; per-song redo is OUT of 1.1 | nothing | done | no |
| HV-183 drum and bass tempo | 170-176 | RE-ACCEPTED 18 Nov, in integration | closing run | closing run | no |
| HV-188 keymap new rows | in integration | ACCEPTED 19 Nov | closing run | closing run | no |
| HV-196 greyed items explain themselves | text | ACCEPTED 23 Nov (suite clean at tip) | nothing | done | no |
| HV-187 rename PRO to Harvesta | strings | merged; 13 leftover strings fixed | real Setup/updater run in a sandbox (HV-175 rules) | sandbox run | no |
| HV-189 one download (Setup exe) | release.ps1 | built on main cc97cd0b | real dry run, plus a 1.0.2 install updating itself in a sandbox | sandbox run, then Gate | no |
| HV-175 per-user install, no admin | in integration | built; sandbox cases A-J not recorded as done | sandbox cases A-J on the Yoga | sandbox run | no |
| HV-177 hand-edited grid kept | in integration | built, 981/0 | one Yoga check (re-analyse a hand-edited song, copy only) | Yoga check | no |
| HV-126 recording tracklist/cue | in integration | built (audible-only); waits for the recorder REA and the closing run | REA on the recorder, Yoga recording check | Carbon/Yoga window | no |
| HV-129 key match button | in integration | built, REA done; waits for the measured click check | click check on the Yoga | Yoga check | no |
| HV-136 dark-booth + cheat sheet | in integration | built, keys F8/F9 free | Yoga look check of the booth mode | **user looks** (one screen) | look |
| HV-164 setup-guide restyle | branch v1.1-setup-restyle is in integration | BACKLOG still says "NEXT"; code state needs a DEV1 check | confirm the restyle is complete, then a look check | **user looks** | look |
| HV-156 Loop Deck phase 1 | in integration | NOT acceptable (DEV1's own verdict): items (2)(3)(5) partial, (6) LIST load not done; hand-over count gap (counting only) | finish (6), verify (2)(3)(5), count fix on v1.1-hv156-ho-count | Yoga soak (60 min cap) | no |
| HV-185 SYNC glide, HV-144(b) | accepted 19 Nov | branch v1.1-sync-glide tip is NOT an ancestor of 2dcb0333; an HV-156 commit uses its rate. Needs a git check that the glide is really in integration | DEV1 verifies (XS) | grep + suite | no |

## 2. Open bugs

- **HV-192 live stems freeze/dropout (priority).** User facts: 1.0.2, no stem job, deck at NORMAL speed, KEY LOCK OFF. Two valid 30-min runs were clean (1.0.2 and int.6). One extra 30-min Yoga run is approved (N3: seeks, hotcues, loops, stem cuts, two decks; no gain verb, so gain between stems is not covered); running on 1.0.2, then int.7. Not shown to be a 1.1 regression. Leads: stem re-prime after seek/hotcue/loop, mutes, two-deck load, deck-click restart path, HV-178 pin/breaker, worker-pool wait.
- **HV-165 wording** (above).
- **HV-156 counting gap** (above, counting only, not a defect).
- **HV-179 production caveat:** the audio thread's "never waits" guarantee is not airtight (an awake worker can still be waited on, workpool.rs:285-300). The test fix is in (2dcb0333). Real fix: a timeout/bypass on that wait. Size S-M, DEV2.
- **HV-139 heat.7:** not run (usage limits). Branch v1.2-heat-shed is NOT in integration; it is a 1.2 row. Run only if the user wants heat proof in 1.1.
- **Stem bleed** (user report with HV-192): no separate row; folded into HV-192. I propose splitting it into its own row if N3 shows nothing.
- **Unverified in this list:** the HV-185 glide and the completeness of HV-164.

## 3. Outstanding user requests

- **HV-193 onboarding audit (S4 and unknown controllers):** desk audit done (11 stuck points). The sandboxed clean run waits for HV-192 and my go. Stuck points: the S4 is not a known device; the only path is the 10-minute guided set-up (2 decks, no jog/pads/LEDs); non-MIDI controllers are never listed; the driver notice only fires for known devices. The fixes are HV-195 and HV-197.
- **HV-194 Preferences sweep:** done at the desk: 27 greyed or inert places and 5 placeholder pages (External Sync, Timecode Setup, Remix Decks, Streaming, Broadcasting). The "make it work" and missing-Traktor-4 lists are NOT ranked by the user. Needs the user (desk, about 10 min).
- **HV-195** unmapped-controller help in the pre-gig check: S, planned 1.2, now proposed 1.1.
- **HV-197** Add-a-controller three-step flow (Device Setup moves under Advanced, S4 entry folds in): L; the user said build in 1.2, now proposed 1.1. The user looks at Yoga frames before acceptance.
- **Placeholder pages** (user: "no greyed out spaces"): each needs a real build or a hidden/explained state. Broadcasting is HV-160 (1.2). The rest are new rows to make once the user ranks the HV-194 lists.
- **Earlier user requests not built or not placed in 1.1:** HV-160 Broadcasting (queued, desk first), HV-133 performance capture, HV-135 suspect queue, HV-141 audio controls off the UI frame, HV-137 read-ahead and HV-138 audit (both accepted for 1.2, waiting for the merge), HV-169 downbeat (accepted at 88 %, bench pending), HV-170 guest phones (in progress), HV-180/181/182 library from Discogs/MusicBrainz and similar songs (built, Yoga checks open). These are the user's chosen 1.2 rows; I have not moved any into 1.1.

## 4. Held or dropped (for the user to say if any come back; I reinstate nothing)

HV-108 vinyl (dropped, replaced by HV-184 SDK), HV-123 dynamic grid (held 19 Nov), HV-124 trimodal EQ (to v2), HV-127/128/130/131/132/134 (rejected 16 Nov), HV-036 own DB2 driver (parked), HV-091 Pioneer simple part (1.x), HV-111 skins (unmerged, 1.3 groundwork), HV-115 cdj3k ideas (candidate; ALC bench blocked, no hardware), HV-161/162 broadcasting extras and video streaming (v2/v3), HV-157/158 looper and sequencer decks (1.2 placeholders), HV-190/191 Photon bench and two stems tiers (proposed 1.2), HV-174/184 platform and SDK (1.3/1.4).

## 5. Size, who builds, what closes it (new work; DEVs on Sonnet/Haiku)

| Item | Size | Builder | Closing check |
|---|---|---|---|
| HV-165 wording | XS | DEV5/DEV1 | suite |
| HV-185 glide check | XS | DEV1 | suite |
| HV-156 finish | M | DEV1 | Yoga soak, 60 min |
| HV-179 caveat | S-M | DEV2 | suite + Yoga 30 min |
| HV-192 fix (after the trace) | unknown | DEV1/DEV2 | Yoga 30 min |
| HV-195 | S | DEV5 | suite + frame |
| HV-193 sandbox run + fixes | M | DEV1 | sandbox run (HV-175 rules, simulated controller) |
| HV-194 placeholders/greyed (after ranking) | M-L | DEV3 | Yoga frames |
| HV-197 Add-a-controller | L (2-3 builds) | DEV3 + DEV1 | Yoga frames, user looks |
| HV-136, HV-164 looks | XS | none | **user looks** |
| Sandbox Setup/updater runs (HV-175/187/189) | M | Packaging | sandbox run |

## 6. Proposed order, effort, risks (guesses)

1. Now: finish agreed work (HV-165 wording, HV-185 check, N3 for HV-192). 1-2 days (g).
2. HV-156 finish, HV-179 caveat, HV-195, and the user's ranking of the HV-194 lists (the only blocker that needs the user). 3-5 days (g).
3. HV-193 sandbox run, HV-194 fixes, HV-197. The largest block: 2-3 weeks (g), limited by Yoga windows and usage limits.
4. Install/update sandbox runs (HV-175/187/189) once the code is frozen: 2-3 days (g).
5. One closing session on the Yoga (about 90 min) plus the user's look checks, then the Release Gate.

Rough total: 4-6 weeks for the wider 1.1 (g), against about 1 week had 1.1 shipped as built.

Risks: HV-197 is size L and may split; Yoga windows and usage limits have already bitten (DEV5, Harvesta-test); HV-192 may need a long trace; every added row needs a full suite at its tip (my rule). Each added item delays the v2 bench gate by about its own length. I do not hold the gate date in this chat, so V2.0 REQ should restate it; widening adds roughly 3-5 weeks to it (g).

Frugal plan: Sonnet/Haiku DEVs, max 3 working, no fan-outs, task caps XS 5 / S 15 / M 40 / L 80 min.

## One scope question for the user

Do you want all of section 3 (HV-193 fixes, HV-194 gaps, HV-195, HV-197 and the five placeholder pages) inside 1.1, accepting roughly 4-6 more weeks (g), or the first four items in 1.1 and HV-197 plus the placeholder pages in 1.2? Please also rank the HV-194 "make it work" and missing-Traktor-4 lists, since that work cannot start without it.


---

# UPDATE 23 Nov (evening): user decisions, new scope, rows pending in 1.2

User decisions (verbatim via Strategy, ROADMAP 19791ad): "i need to see 'dark booth', the 'setup guide restyle' and the 'loop deck'. Bring HV-179 and HV-139 forward and fix them. why are we waiting on hv-192? cant we proceed with that? proceed with HV-194, hv-195 and hv-197. ... im ok to slip on dates, to get these features built. 1.scope, yes put them in 1.1 as you recommend. 2.ranking i think i have."

## A. Scope now in 1.1 (recorded in BACKLOG.md)

Everything built, plus HV-193 fixes, HV-194 gaps and placeholder pages, HV-195, HV-197, HV-179 (production caveat) and HV-139 (heat guard). HV-192 blocks nothing else; only its own fix waits for the N3 trace. HV-193's sandboxed run has no technical dependency on HV-192, so it is released.

## B. Ranking of the HV-194 lists

Searched BACKLOG.md, the HV-194 row, the research note (hv194-prefs-sweep-and-add-controller-mockup.md) and ROADMAP: no ranking of the "make it work" or missing-Traktor-4 lists is recorded anywhere. DEFAULT ORDER used (the user can change it): (1) what a new user meets first: Stem Files Location live, Save created Loops and Samples, Input/Output routing reasons; (2) Traktor parity: Effects Send routing, External Sync (Link/MIDI clock), Broadcasting (HV-160), Mix Recorder latency, Stripe View Fit, Advanced Tabs 2x2; (3) keep-with-reason pages: Timecode, Remix Decks, Streaming, Decks Layout platter/scope; (4) dead controls: remove or keep (NI mixers, Fullscreen Resolution, usage radio).

## C. Rows pending in 1.2: why, who decided, what is left

Why "pending": each is waiting for the 1.2 merge and closing run, a plan we made on 18-19 Nov (1.1 first, 1.2 after). "Who decided 1.2" is quoted where the user chose it; otherwise it was our own placement. Every v1.2 branch is behind integration 2dcb0333 (7 to 14 commits) and needs a merge and a full suite at its tip before acceptance. Tips are from git on 23 Nov and several have moved since BACKLOG's text.

| Row | What | State (git) | 1.2 decided by | Left to finish | Size | Needs user / desk / hardware | Into 1.1 now? |
|---|---|---|---|---|---|---|---|
| HV-137 read-ahead file check | flag damaged files early | ACCEPTED 18 Nov, v1.2-readahead 963852e8, 986/0 | user kept it ("keep 1, 4, 8, 10..."); 1.2 was our placement | merge into integration, suite, closing run | XS | no | YES, no blocker |
| HV-138 library audio-quality audit | report on library quality | ACCEPTED 18 Nov, v1.2-audit 0763c2ca, 1000/0/62 | same as 137 | merge, suite, heat-guard hook (with HV-139) | XS | no | YES, no blocker |
| HV-169 reliable first downbeat | first cue lands on the real downbeat | ACCEPTED at 88 % (user 19 Nov), v1.2-downbeat 07969993 (BACKLOG still names 8201a8c9) | user, 17 Nov ("1.2") | Yoga cost bench (120 ms / 6 %), merge, suite | S | no | YES; bench needs a Yoga window |
| HV-180 library fill-in from Discogs/MusicBrainz | label, year, artwork | built (1)-(7), (9), v1.2-metadata a429e0c4 (BACKLOG names 661d54b0), 1156/0/62 at the older tip | user, 18 Nov ("in v1.2") | Yoga live check (one song); optional AcoustID key and Discogs token are the user's own (no agent makes keys) | S | optional user keys | YES; works without keys (tags only) |
| HV-181 more by this label/artist | Discogs links | core done with HV-180 | user, 18 Nov ("prioritise 2, then 1. in v1.2") | finish with HV-180, tests | S-M | Discogs token (optional) | YES |
| HV-182 similar by sound | ranked similar songs | built model-agnostic, v1.2-similar 05a28fb9, 995/0/60 | user, 18 Nov (as 181) | Yoga bench, model download (on hold: an official download needs the user's OK), labelled set (user OK), dig-deeper (8) | M | model download OK, labelled-set OK | PARTLY: the model-free part yes; the model part waits for those OKs |
| HV-170 guest phone app | built-in server, now playing, requests | in progress, v1.2-phone d330393a (BACKLOG names 041590ce) | user, 17 Nov (chosen for 1.2 "its last item") | DJ phone pairing, Yoga load test (30 simulated phones, 60 min cap), the Windows firewall question is the user's | L | the firewall question (user) | YES; no hard blocker; the largest of these |
| HV-141 audio controls off the UI frame | controls never go dead on a slow frame | queued, no code | our own placement (size L, risky) | whole build, DEV1; overlaps v2 stage 1b | L (3-5 days) | no | YES but RISKY; touches controller input paths; do after HV-156 |
| HV-160 broadcasting (Icecast) | stream the mix to a server | desk study and REA done (19 Nov); no code | user chose the feature 17 Nov ("proceed"); 1.2 placement was ours | whole build; test needs an Icecast server on the mini PC (an official download: needs the user's OK per the downloads rule) | L | the server download OK | YES; no hard blocker, one OK needed |
| HV-133 performance capture | record the set, replay it | no code (status "new") | user 16 Nov ("agree with your placement recommendations") | the whole build; MIDI part needs the one read-only DB2 sitting (M5) | M-L | M5 sitting (user, read-only, nothing sent to the mixer) | PARTLY: the audio and determinism parts yes; the MIDI part waits for the sitting |
| HV-135 grid/key suspect queue | review doubtful grids and keys | queued, DEV3 desk study, rekordbox part done; Serato part not done | user kept it 16 Nov; 1.2 ours | desk study finish, build; designed with HV-123 (HELD), so the dynamic-grid part cannot come back | M | none | PARTLY: the tempo/key suspect part yes; no dynamic-grid part (held) |

Hard blockers: none outright. Needs-an-OK items: HV-160 (Icecast server download), HV-182 (model download, labelled set), HV-133 (M5 sitting), HV-180/181 (optional keys). Nothing is reinstated that the user held or dropped.

## D. New order and honest calendar guess (g = guess)

1. Now (days 1-3): HV-165 wording merge, HV-185 glide check, HV-192 N3 trace, the user's look sitting (dark booth HV-136, setup guide HV-164, loop deck HV-156) via Packaging.
2. Days 3-10: HV-179 caveat, HV-139 merge and heat.7, HV-156 finish, HV-195, merge of the accepted rows HV-137, 138, 169, 180 (each: merge, full suite read).
3. Weeks 2-4: HV-193 sandbox run and fixes, HV-194 gaps by the default order, HV-197 (L, 2-3 builds), HV-181, HV-170, HV-182 model-free part.
4. Weeks 4-6: HV-141 (risky), HV-160, HV-133, HV-135.
5. Last: sandbox install/update runs (HV-175/187/189), one closing Yoga session (about 90 min), the user's look checks, then the Release Gate.

Calendar guess: 7-10 weeks (g) for the full wide 1.1, up from 4-6 weeks (g); the largest items are HV-197, HV-170, HV-160, HV-141. Throughput is limited by usage limits and Yoga windows (max 3 DEVs, Sonnet/Haiku). This pushes the v2 bench gate by about the same extra weeks (g); Strategy and V2.0 REQ hold the gate date.

Risks: HV-197, HV-170 and HV-141 are L; every merged branch needs a rebase and a full suite at its tip (they are 7-14 commits behind); a bigger 1.1 raises the chance of an interaction bug, so the closing run covers all of it; usage limits already stopped DEV5 and Harvesta-test.


## E. Rule for the word "accepted" (23 Nov, Strategy)

Every "accepted" in this document and in BACKLOG.md must say (1) on which COMMIT it was accepted and (2) whether that commit is IN integration (an ancestor of origin/v1.1-integration, now bb3ab60d). An acceptance on a branch tip that is not in integration is "accepted on the branch tip; NOT in integration" and is re-accepted after the merge, a full suite at the new tip and a valid Yoga check.

Corrections so far: HV-144(b) (a0f0782b) and HV-185 (a1e84c63) are accepted on their branch tips and are NOT in integration; DEV1 merges them onto v1.1-streaming-merge (int.9 = int.8 + that + HV-156). Section 1 of this document wrongly lists HV-185 and HV-144(b) as accepted without that qualifier; read it with this correction. DEV1's read-only audit of the whole 1.1 merge list against integration is awaited; every other "accepted" row resting on a tip not in integration will be corrected when it arrives, with a list of rows needing re-acceptance.


## F. Accepted at which commit, in integration yes/no (Packaging audit, git, origin/v1.1-integration bb3ab60d, 23 Nov)

Source: C:\HvCapture\listen\1.1-integration-audit-2026-11-23.md. Caveats: it checks the branch tips named in the merge list, not whether each acceptance still holds at the integration tip; rows not on that list (the 11 moved from 1.2, HV-193 to HV-197, HV-198) are not covered.

| Row | Accepted at commit | In integration |
|---|---|---|
| HV-129 key match | 9047c84e | YES |
| HV-126 recording tracklist | a15582de | YES |
| HV-136 dark booth | 35732d5a | YES |
| HV-145 / HV-173 stem settings | 6f437377 | YES |
| HV-156 loop deck, first part | 6c0a748e | YES (not accepted as a whole) |
| HV-156 finish | ccb96cbc | NO (in review, trial merge clean) |
| HV-164 / HV-165 guide restyle | 6008e1d2 | YES |
| HV-177 hand-edited grid | e10f1ed8 | YES |
| HV-175 per-user install | bce3d515 | YES |
| HV-183 drum and bass tempo | 08169025 | YES |
| HV-188 keymap new rows | 0704c390 | YES |
| HV-144(b) streaming | a0f0782b | NO (33 files, trial merge CONFLICT in engine.rs/rt.rs) |
| HV-185 SYNC glide | a1e84c63 | NO (33 files, trial merge CONFLICT) |
| HV-179 bounded wait | 1ed26ecf | NO (1 file, clean; in review) |
| HV-139 heat.7 | 40be8ba2 | NO (6 files, clean; in review) |
| HV-111 skins | 81c96d8f | NO (held, 1.3 groundwork) |

Accepted rows that need re-acceptance after the merge: HV-144(b) and HV-185 (conflicting merge, re-accept after the merge, a full suite and a valid Yoga check). HV-156 finish, HV-179 and HV-139 are not yet accepted. Accepted rows that ARE in integration still get the 1.1 closing run, because their acceptance was at their branch tips, not at the integration tip.


## G. int.9 and the user's look result (23 Nov, Strategy)

- User look PASSED on int.7 (03b0de1b), verbatim: "Dark booth and setup guide look good.   Proceed". HV-136 (35732d5a) and HV-164 (6008e1d2) are in integration; both now wait only for the full closing run on int.9. Captures: look-sitting-2026-11-23.
- int.9 = streaming-merge 72f92017 + HV-179 + heat-shed + loopdeck-finish a5a9a2f0 + HV-187 strings (7d958c90).
- HV-179's int.8 Yoga run was not valid (stems already existed) and is being rerun on int.9.
- int.9 jobs: the Loop Deck look (user), the HV-185 check, the HV-144(b) check.


## H. HV-156 Loop Deck: look accepted, scope changed (23 Nov, Strategy, user words)

- User, verbatim: "close it after the pick, loop deck look is accepted." Look accepted on int.9; frames in look-sitting-2026-11-23.
- Scope change (size M-L, still 1.1): 8 rows per Loop Deck (was 4), plan for up to 2 Loop Decks. Removed: tempo fader, jumps, STEM, waveform strip/marker, hotcue/MOVE-CUE-GRID row, transport row. Kept: loop rows, SYNC, MASTER. Recorded loops window closes after pick; clear-one-loop per row; doubled-word text fixed.
- X1: loops 1-8 on the 8 bottom buttons in the hotcue layer; unshifted = start/stop on beat, SHIFT = play instantly. Mapping subject to DEV3's research and the user's look at a proposed table.
- Soaks: eight-loop and 2x8. HV-156 is not final until the final-line suite and the eight-loop soak.

- X1 answers (user, verbatim): "1. screen only. 2. make them live. 3. yes dim." Screen-only clear; loops 1-8 live in all layers; third (dim) LED level. Mapping table returns to the user before the X1 build; open: quantised stop in looprec.rs.

- Loop key (user: "yes, inherit the song's key for deck loops"): see HV-200; key-bench 6ca22ef; step S; Find keys off by default.
- Yoga guard: unattributed bursts on 23 Nov at 08:16, 11:25-11:29, 17:46 and 23:54 (user confirms not him). Harvesta-test attributes from the System event log if it recurs. HV-179 redo #2 was voided by it.

- HV-179 (24 Nov): third int.8 soak hv179i8d passes the worker-pool question; ASIO open-stall at 00:04:48 is a WATCH item; final acceptance after the final-line suite plus a closing run. Guard bursts: 08:16:56, 11:25:22, 11:28:55, 17:46:47, 23:54:55 (23 Nov).

- HV-139 (24 Nov, Strategy ruling, user may reverse): heat.7 idle and two-deck PASS, load stage not observable; accepted on heatguard.rs unit tests plus a realistic heat measurement in the closing run (4 decks with stems, one separation, Loop Deck 8 loops, 30 min, stop at 90 C). Gentler synthetic test dropped.

- HV-139 REOPENED (24 Nov, Strategy): only guard level 2 wired; levels 1/3/4/5 shed nothing and the banner overstates; realistic run hv139i12 hit 96 C and throttled within 80 s. Build authorised on branches, merged after the user's morning look: (a) wire levels 1/3/4/5 (S); (b) hold_heavy() defer heavy jobs at 85 C+, 2 min max, click-to-override, release under 83 C (M); honest banner text; staggered realistic Yoga re-run. MORNING LIST: both items.

- User decisions 24 Nov morning ("1-6.  I accept all the recommendations"): (1) heat-levels/heat-hold/heat-slope merge into 1.1 after the staggered Yoga re-run proves the slope governor; HV-139 stays reopened. (2) Short crossfade at next-bar loop swap (HV-156). (3) Loop Deck loops saved to the store. (4) Key frames with a known-key test source. (5) HV-180 HELD, one narrower question later. (6) HV-194 default order accepted. Open for the user: real-X1 LED dim/blink check (HV-156 step 1). HV-197/194/195/160 sequencing: Packaging, after heat and loop work.

- HV-180 (user: "i dont mind.    whichever is the best."): held removed; MusicBrainz + Cover Art Archive, no Discogs; artist/title/release id only; 1 req/s; per-track clearable; library-wide off by default; sequenced after heat and loops, before HV-197. HV-181 needs its own service decision (built on Discogs); HV-182 none.

- HV-156 layout (user, 24 Nov): four sizes (Small hover, Medium two lines, Large selected-row-opens, Extra large two slots as timeline); deck Loop length 4/8/16/32 for new recordings; longer loop extends the deck (to confirm on frames); frames to the user before merge. Open with the user: HV-139 heat choice (a)/(b)/(c), real-X1 LED check.

- User (24 Nov): heat option (a) accepted (spike to 93-95 C at separation start accepted); levels/hold/slope merge into 1.1; hot-only low-thread separation on a branch, merged only if one Yoga proof run stays under 93 C. X1 LEDs dim/bright/blink accepted by design, not verified on hardware: first real-X1 sitting.

- HV-139 low-thread proof (int.17, hv139i17) FAILED: one thread still peaked at 94 C at +23 s; v1.1-heat-lowthread 04a48679 stays off 1.1; option (a) alone stands; levels/hold/slope cherry-picked by DEV1 (pending); no more heat proof runs; trigger-temperature question withdrawn.

- HV-156 (user, 24 Nov): "being able to play a loop at any point in the cycle is a benefit."; XL timeline fix in int.21; builds 1-3 on v1.1-loopdeck-sizes 63e0686d (1150/0/63); frames pending on int.21.
- Yoga deep clean (Strategy, 24 Nov): group 1 done (74.33 GB, 190 tasks, log C:\HvCapture\listen\yoga-deep-clean-log.md); group 2 + int13key/k2/k3 + hv178-dryrunTEST approved by the user ("yes to all three"), in progress; C:	ools KEEP ("leave c	ools."); HV-178 run-folder auto-cleanup approved and deployed (dry-run only so far).

- User answers 24 Nov ("Q1.  yes.    Q2.   no.    Q3.  things to include   (3,4,5,6,7,8,9,10,11,12)"): Q1 the 1.1 integration line moves onto v1.1-final-candidate once its suite passes (accepted for 1.1: streaming + sync glide HV-144(b)/HV-185, stall protection HV-179, heat guard HV-139 as accepted, Loop Deck as seen on int.9-int.12; X1 loop mapping not yet checked on hardware); nothing published, 1.1 held. Q2 loop length selector for Loop Decks only. Q3 SooperLooper ideas 3-12 taken as HV-203 to HV-212 (ideas 1, 2 not); spec pass first, release undecided.

- v1.1-integration is at 6e7a5593 (fast-forward to v1.1-final-candidate, suite 1233/0/67; nothing published, 1.1 held). HV-156 FX rule and tempo display recorded (user, 24 Nov). SooperLooper rows HV-203 to HV-212: release delegated to Strategy (S and conflict-free to 1.1, M/L or conflicting to 1.2).


## I. 24 Nov decisions, consolidated (so nothing lives only in a chat)

Each is on its BACKLOG.md row with the user's words; this is the index.

- HV-156 Loop Deck: look accepted; 8 rows per deck, up to 2 decks; removed tempo fader, jumps, STEM, waveform strip, hotcue row, transport row. THREE sizes (Mini, Small = default, Large = two-slot timeline; Medium dropped). Loop length 4/8/16/32 (Loop Decks only), cycle extends to the longest loop (limit 128 beats). Any-bar start kept. SYNC follows the deck sync mode. Trim dials (start/end, one beat per click, SHIFT = a sixteenth, silence, non-destructive). Volume dial per loop. FX1/FX2: per-loop flags are the truth; deck button off / partial "FX1 2/5" / on. Loop row shows loop tempo; deck header shows deck tempo. Delete = one click, undo restores, 512 MB cap on kept loops. Rows fill the slot height; finer waveform slices. Large auto-switches to the four-deck Extended layout; a PLAYING deck can never be covered or swapped (greyed, hover reason, click warning); a stopped loaded deck may be covered and returns. X1: loops 1-8 live in all layers, unshifted = start/stop on beat, SHIFT = instant, LEDs off/dim/bright/blink (not verified on real hardware), clear-one-loop on screen only; final mapping table goes to the user.
- HV-199/HV-200: X1 loop browse and load; Loops in the library browser with inline rename; loops carry a key (deck loops inherit the song's key; main-mix/Ext loops use floor 0.60, margin 0.02, min 12 s; "Find keys" on demand, off by default); loading into a playing row waits for the next bar; default name "Loop 23 Nov 22:14 125 BPM".
- HV-201 Loop Slide, HV-202 Loop Stretch: later, user to define.
- HV-203 to HV-212: SooperLooper ideas 3-12, spec pass first; release delegated to Strategy (S and conflict-free to 1.1, else 1.2). Ideas 1 and 2 not taken.
- HV-158 Pattern Deck (1.2): requirements recorded (spec patterndeck-requirements-2026-11-24.md), UI borrowing study, first-draft canvas, Strategy's delegated decisions (SHIFT clash settled, per-sound start/end and SOLO, best-of-breed sounds, no sample library download until the user names one, no Traktor capture sitting now). Three sizes as the Loop Deck. No build.
- HV-139 heat: option (a) accepted (spike to 93-95 C at separation start); levels, hold and slope pauses merge into 1.1; low-thread session FAILED its proof and stays off; no more heat proof runs.
- HV-185 / HV-144(b): glide cap fix and gain-at-next-load fix on v1.1-glide-cap; criteria and results on the rows.
- HV-213: muted accent #bf522c accepted app-wide (built int.33, merge pending).
- HV-180: MusicBrainz + Cover Art Archive, no Discogs, held removed. HV-181 re-specified on the same. HV-182 unchanged.
- Yoga deep clean (Strategy): group 1 done (74.33 GB, 190 tasks, log C:\HvCapture\listen\yoga-deep-clean-log.md); group 2 + int13key/k2/k3 + hv178-dryrunTEST approved ("yes to all three"); C:\tools KEEP; HV-178 run-folder auto-cleanup deployed (dry-run only so far). Unattributed Yoga guard bursts 23 Nov: 08:16:56, 11:25:22, 11:28:55, 17:46:47, 23:54:55 (not the user).
- 1.1 line: v1.1-integration at 6e7a5593 (= v1.1-final-candidate, suite 1233/0/67); nothing published; 1.1 HELD.
