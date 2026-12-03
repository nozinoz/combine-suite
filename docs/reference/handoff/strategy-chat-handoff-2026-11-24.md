# Strategy chat: handoff before a context clear (24 Nov 2026, evening)

Written by the Strategy chat because the user asked to clear the context of all chats. Read this first after a clear. Everything here was true when written; check git and the notes before acting on it.

## 1. Who does what (user, 23 Nov)
- **Strategy chat (this one)** runs the show: order of work, scope, release content, who builds what. It asks the user directly. Decisions go into `reference/requirements/ROADMAP.md` (keep CRLF: `git -c core.autocrlf=false`).
- **V1+ REQ** (session `local_a6a25915-489a-42d3-a91d-bd8fb7048159`) curates `BACKLOG.md`. **V2.0 REQ** (`local_4787cca8-5294-44fb-8fbb-04d9f209a6c9`) curates `BACKLOG-v2.md` and suite specs. Both report to Strategy.
- **Packaging** (`local_fa0ca665-f711-49f7-8b16-7a5adaf32e55`) runs DEVs (DEV1, DEV3, DEV4, DEV5), Harvesta-test (the Yoga) and builds. Release Gate is the only publisher.
- Frugal plan: Sonnet/Haiku DEVs, at most 3 working, task caps, full suite read at every branch tip.

## 2. Standing rules that bit today
- Nothing irreversible without a yes that names the items. Deletions on the Yoga so far: group 1 and group 2 lists (log `C:\HvCapture\listen\yoga-deep-clean-log.md`); per-run `data\` cleanup under `C:\HvTest\gen` and `hv178*` (new runs only). Not approved: group 3 (rigs in use, about 33 GB newer gen data, installed rc.2, OpenSSH last). `C:\tools` is the user's: keep.
- The user's Yoga power settings may be changed for runs; nothing else on the Yoga.
- Heat limits for Yoga soaks: start under 62 C with no app, ignore the first 90 s, plain close at 93 C, hard stop 96 C.
- No licensing advice; state declared licences as facts.
- When the user is editing a design canvas, READ it again right before publishing (I overwrote his edits once).
- Report peers' claims as theirs; say what I did not check.

## 3. 1.1 status
- 1.1 is HELD from publishing; scope is wide ("make 1.1 a big one"). `origin/v1.1-integration` = `6e7a5593` (streaming + glide, HV-179, heat guard with levels/hold/slope pauses, hv187 names, Loop Deck as of int.12, loop keys, X1 loops). Main untouched.
- HV-192 (live stems freeze on 1.0.2): never reproduced; open.
- HV-139 heat: user accepted a short spike to about 93-95 C at a separation start with 4 stem decks + 8 loops; low-thread mode failed its proof and is off the line.
- Muted accent `#bf522c` accepted app-wide (int.33 commit; merge with the layout line).
- Queued after the Loop Deck: HV-194 Preferences fixes (default order accepted), HV-197 Add-a-controller (L), HV-160 broadcasting (desk first), rows moved from 1.2 (HV-133, 135, 137, 138, 141, 169, 170, 180, 181, 182), HV-193 and install sandbox runs, 2x8 loop soak, closing run. HV-180/181 use MusicBrainz + Cover Art Archive only.

## 4. Loop Deck (HV-156), in build
- Spec: `reference/requirements/specs/loopdeck-layout-approved-2026-11-24.md` (section 0: THREE sizes: Mini, Small (default), Large = two deck slots; Medium dropped). Canvas: https://claude.ai/artifact/2jfzVesGwDu8CFb6tFWhH3 (source copies in `reference/design/loopdeck-canvas/`; the user edited sizes there).
- Decided: 8 rows; rows fill the slot (targets Mini 26, Small 24, Large 68; floors 16 / 18 / 44); loop length 4/8/16/32 in the deck top strip (Loop Decks only); a loop may start on any bar; SYNC works as other decks (Beat Sync default, Tempo Sync, off); volume dial per loop; START/END trim dials (one beat, SHIFT = a sixteenth, trimmed part silent, non-destructive); delete is one click and UNDO restores it (512 MB cap on kept loops); finer waveform slices; FX1/FX2 for the deck and per loop (per-loop flags are the truth; deck button off / partial with a count / on; a press sets all on, next press all off); row shows the loop's tempo, header the deck tempo; Loop Slide and Loop Stretch dials LATER.
- Large: offered everywhere; choosing it in a two-deck layout switches automatically to the four-deck Extended layout. NEVER swap out a playing deck: converting a playing deck, or covering a playing deck with Large, is greyed with a hover reason and a warning on click; a loaded stopped deck may be covered and comes back when Large is left; a covered deck cannot be started.
- Build line: `v1.1-loop-layout` / `v1.1-loop-layout-2` (DEV3); last frames int.32 (Large works on the Yoga), int.33 (accent), int.34 (delete-undo, trims). Open on DEV3's int.35 list: blank panel in the Parallel layout, jump arrows still drawn, dial labels (VOL, START, END), the empty band above the SYNC row, wider lane, the layout auto-switch, the playing-deck rule. Frames: `C:\Claude\ArtCraft\Harvesta\look-sitting-2026-11-24\`.
- Pending notes: FX routing note (`reference/research/loopdeck-fx-routing-2026-11-24.md` exists; size not yet reported to the user); SooperLooper spec for ideas 3-12 (`specs/loopdeck-sooperlooper-ideas-2026-11-24.md`): S-sized, conflict-free ideas go into 1.1, M/L to 1.2, split per idea still to confirm.

## 5. Pattern Deck (HV-158), 1.2, design only
- Requirements: `specs/patterndeck-requirements-2026-11-24.md`. Design draft and Strategy's decisions: `specs/patterndeck-design-draft-2026-11-24.md`. Studies: `research/patterndeck-study-2026-11-24.md`, `research/patterndeck-ui-borrowing-2026-11-24.md`. Canvas: https://claude.ai/artifact/AkV1SdKtt4WUjASrokp3SQ (source in `reference/design/patterndeck-canvas/`; not seen rendered by me).
- User leans to io-808; GrooveCell for pads and sound tuning; three sizes as the Loop Deck; 8 sounds; Large gets the same layout auto-switch and playing-deck rule.
- Waiting on the user: look at the canvas; approve the X1 mapping table (design draft section 4); confirm SHIFT (unshifted = mute, SHIFT = live hit, snap by QUANT), start/end + solo, and the sounds plan (shipped 808 samples by default; a generated kit from Plaits + io-808 after a listening bench). Engine design note requested from Packaging behind 1.1 work. No Traktor capture sitting.

## 6. Open with the user right now
- Loop Deck: does leaving Large return to the earlier layout (my assumption)? Overdub on a trimmed loop writes the whole loop (my ruling). Loops over 128 beats refused.
- Pattern Deck items in section 5.
- Later, one question each when reached: Icecast test download (HV-160), similar-songs model download (HV-182), DB2 read-only sitting (HV-133), Yoga group 3 clean-up, the go to publish 1.1.
- A real-X1 check of the loop LEDs (dim, bright, blink) whenever he can.

## 8. UPDATE at the clear (24 Nov, late): read this before sections 4-6
- **All chats were cleared on the user's word.** Cleared by Packaging: DEV2, DEV3, DEV4, DEV5, Harvesta-test, Release Gate (session ids unchanged; each knows nothing: point it at its own handoff first). Packaging cleared itself after its final message. V1+ REQ and V2.0 REQ said they were clearing themselves (not confirmed). **DEV1 (`local_a90099dc-c39e-4ad1-8359-8a2aca1ea7b7`) REFUSED** (Remote Control): the user must type /clear there.
- **Handoffs**, all in `reference/handoff/`: `packaging-handoff-2026-11-24.md` (b2e0a67; roles, rules, branch tips, build hashes, Loop Deck rulings, open items), `dev1-`, `dev2-`, `dev3-loopdeck-`, `dev4-`, `dev5-`, `harvesta-test-`, `release-gate-`, `v1plus-req-`, `v2-0-req-handoff-2026-11-24.md`.
- **Code state:** `v1.1-integration` 6e7a5593, nothing published, main untouched, 1.1 HELD. Loop Deck line `v1.1-loop-layout-2` tip 377b1e94 (suite 1193/0/63 per DEV3), exe int.39 at `C:\HvCapture\int39` (sha256 prefix 817758fc), not yet on integration. Accent branch `v1.1-accent-muted` dacb399e (int.33) to merge onto the final layout tip.
- **DEV3's next steps:** block starting a covered deck at the start-command level, with a silence test; remove the return-to-earlier-layout (user chose B: leaving Large STAYS in the four-deck layout); then final frames from Harvesta-test (Parallel -> Large -> Extended; greyed control with reason; the warning notice; cover and restore; trim START drag; Large lane width).
- **Open:** DEV4's SooperLooper spec and Pattern Deck engine note (see the dev4 handoff); HV-180 (real-network check waits for a go); HV-195 wording; Yoga group 3 needs named yeses; `ToastEnabled=0` left in HKCU on the Yoga. Yoga idle, 110.6 GB free, power at baseline.
- **Walk-through with the user of what waits on him (in progress when cleared):** item 1 answered **B** (stay in the four-deck layout after leaving Large); item 2 the Pattern Deck X1 mapping **approved** with his change (normal press = play the sound, HOTCUE layer = cue, plays only while held, SHIFT = mute; see `specs/patterndeck-design-draft-2026-11-24.md` section 4); **item 3 pending:** his look at the Pattern Deck canvas (three frames; the drafts do not yet show the approved mute/play arrangement); **item 4 pending:** the real-X1 check of the Loop Deck LEDs (dim, bright, blink). After those, nothing waits on him except the later one-question items in section 6.

## 7. Clones on the mini PC (read-only, nothing built)
`C:\HvCapture\research\`: sooperlooper-src, io-808-src, hydrogen-src, giada-src, eurorack-src (Mutable Instruments Plaits).
