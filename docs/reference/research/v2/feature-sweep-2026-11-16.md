# Missed-feature sweep, 2026-11-16

Five finders (gig failures, preparation, performing, practising, other DJ apps), then one checker per candidate against app/src, the backlogs, the roadmap, the specs and features.json. Read-only. Grouped and placed in the messages to V2.0 REQ and V1+ REQ the same day. Each entry: the checker's verdict, a one-line description, the suggested place and size, and its evidence.

## 1. Wrong-routing and silent-channel guard (partly_covered)

A sound-check page plays a quiet tone on each deck's DB2 channel pair and tells the DJ in plain words which DB2 channel meter should move. It also warns when a deck is loaded and playing but its output pair is unassigned or silent.

- Place: Harvesta 1.1 for the sound-check page: a manual tone per DB2 pair and a plain 'DB2 channel N should show a signal' guide, as a step in or beside the HV-049 pre-gig check. It is a small, self-contained addition to a built feature, and it needs no new hardware. The automatic 'dead channel' inference is mostly not feasible in software, so keep that part optional or park it. Harvesta can only see its own digital output. Unless a DB2 USB return carries the signal back, it cannot see a pulled cable, a cue send or a wrong channel input. If the app does read a loopback, such as the mix return on the External Input pair, that check could follow in 1.2. Do not put it in v2 or v3.
- Size: S for the sound-check tone page and the HV-049 routing item. M or more for any auto-detect, and only if a DB2 return path can be read.
- Builds on: app/src/pregig.rs:946 (run_with and the Item pass/fix list). Add a routing item and a sound-check page here.; app/src/outputs.rs:596-641 (the External routing matrix and the DB2 map A 1/2, C 3/4, B 5/6, D 7/8). Use it to know which pair each deck feeds.; app/src/engine.rs:286-307 (the peak/RMS accumulator) for per-pair level measurement of what Harvesta sends.; app/src/outputs.rs:169 (preview_unassigned), the existing plain-words routing warning pattern.; app/src/ui_devices.rs (the Devices page, to host the sound-check page).
- Evidence:
  - reference/requirements/BACKLOG.md:103 (HV-049, built): the pre-gig check is read-only and checks the DB2 stream, driver, firmware, X1s, power and disk. It does not check which output carries which deck.
  - app/src/pregig.rs:948: the log line says the check 'only reads: nothing is sent to the devices'. So it sends no test tone and checks no routing.
  - reference/requirements/BACKLOG.md:100 (HV-046, built): the Devices page shows live DB2 and X1 state, driver and firmware, and 24 h of dropouts and stalls. It does not show per-channel signal.
  - reference/requirements/BACKLOG.md:101 (HV-047): fixes the DB2 routing to A 1/2, C 3/4, B 5/6, D 7/8 at plug-in. It does not verify it.
  - reference/requirements/BACKLOG-v2.md:114 (V2-078, set check) and IDEAS-REGISTER.md IR-027/IR-130 cover gig-readiness of the playlist and files. They do not cover audio routing.
  - app/src/outputs.rs:169 preview_unassigned returns a plain-words warning when the Preview Player has no output. It is a config check only, and it is the only routing diagnosis in the code.
  - app/src/outputs.rs:596-641 and 818-850 build the External-mode routing matrix and a test-only tone() track. There is no tone generator in the shipped code.
  - app/src/engine.rs:286-307 (a peak/RMS accumulator) and engine.rs:859 master_meter show Harvesta measures its own digital output. Nothing reads what the DB2 receives, so a dead analogue or cue fault cannot be seen from software.
  - Greps of BACKLOG, BACKLOG-v2, IDEAS-REGISTER, ROADMAP and the feature-candidates spec for 'test tone', 'sound check', 'silent channel' and 'dead channel' found no matching item. The only hit is MODULES-v2.md:150, which mentions a sound check as the DJ setting the channel fader.

## 2. Input lock and spill mode (partly_covered)

A gig-safety lock, set from an X1 button or a key chord, that ignores keyboard, trackpad and touch input (or only the dangerous keys: load, eject, quit, delete, analyse) while the X1s and DB2 keep working, and a longer chord unlocks it.

- Place: Harvesta 1.1. It is a small, gig-safety change on existing input code with no new hardware. It is not Traktor parity, so it is not needed for 1.0. Fold the 'dangerous keys only' profile in with HV-068's load guard.
- Size: S (M if the lock covers touchscreen and pointer events everywhere, and if the X1 lock button needs a new mapping and LED state)
- Builds on: app/src/ui_controller.rs:271 handle_keys: the single place where every key event is turned into mapped actions. It already skips keys while 'typing' or in learn mode, so a 'locked' or 'dangerous keys only' filter fits beside keyboard::should_dispatch.; app/src/ui_controller.rs:273-274 x1_frame and midi_frame run before the key loop, so X1 and DB2 MIDI input stay live while keyboard events are dropped.; app/src/keyboard.rs: the Combo and Ctl command list. The 'dangerous' set (load, eject, quit, delete, analyse) can be a tag on commands.; app/src/ui_browser.rs and app/src/ui_deck.rs: pointer and drop handlers, which need one 'input_locked' flag to refuse loads, drag-drop and context-menu deletes.; app/src/app.rs:2495 close_requested: where the quit guard goes.
- Evidence:
  - No row in BACKLOG.md, BACKLOG-v2.md, IDEAS-REGISTER.md, ROADMAP.md, MODULES-v2.md or specs/feature-candidates-2026-11-16.md mentions an input lock, spill mode, kiosk or lock-keyboard feature (keyword greps for lock, spill, kiosk, accidental, safe mode, touchscreen all found nothing relevant).
  - No input lock in app/src: grep for input_locked, lock_input, kiosk and ui_lock found no match. The only lock hits are key lock and library locks.
  - Partial cover: BACKLOG.md:123 (HV-068) keeps Traktor's Preferences > Loading > 'Load only into stopped deck', which stops a keyboard, mouse or X1 load ejecting a playing deck. It is a load guard only: no unlock chord, and it does not cover delete, quit, analyse or hotkeys.
  - Partial cover: IDEAS-REGISTER.md:384 (IR-024) covers locking a session, which is unrelated to input lock.
  - BACKLOG.md:164 (HV-108, vinyl mode) mentions guests playing, but not a lock for guest or handover use.
  - Not a conflict with a decision: no decision forbids it, and it needs no hardware, which fits the no-new-hardware rule.

## 3. Tagging sprint on the X1: audition, tag, advance (partly_covered)

A tagging mode that plays each untagged track from its most energetic part and lets you set its role and energy with X1 buttons, then loads the next track, with a remaining counter and one-step undo, saving into the MyTag store only.

- Place: v2 stage 4 (Crate first version), as a slice after MyTag (V2-012) and energy (V2-105) land, with the inbox. Not Harvesta 1.1/1.2: the MyTag store and energy column it writes into do not exist in v1 and are v2 items; it would need a store built first. Section-based start point also wants V2-055 sections (or fall back to start-of-track / a fixed offset).
- Size: S (on top of V2-012 and V2-105; M if it also has to build the section-picking start point)
- Builds on: app/src/app.rs:1645 (toggle_preview); app/src/engine.rs:2134 (preview_step); app/src/outputs.rs:169 (preview routing to headphones); app/src/controllers.rs (X1 mapping layer); app/src/collection.rs (library; where tag store would hang)
- Evidence:
  - MyTag store is planned, not built: V2-012 (BACKLOG-v2.md:50, 'DB only', M, chosen), IR-003 (IDEAS-REGISTER.md:33), Crate record spec section 3.10 (specs/crate-record.md:431-446), Crate stage 4 slice 2 (specs/crate-stage4-plan.md:43-50); ROADMAP.md:304 stage 4. No MyTag in app/src (grep empty).
  - Energy 1-10 typed column planned: V2-105 (BACKLOG-v2.md:133; feature-candidates B3 line 25: by hand first, stage 4); explicitly not a MyTag group (feature-candidates:49).
  - Consumers planned: V2-106 set arc planner (BACKLOG-v2.md:134), V2-013 what-next (feature-candidates B6 line 28, after stage 4 slice 2). Crate stage 1/4 also plans an inbox for new arrivals (ROADMAP.md:304).
  - Tags-never-in-files rule: HV-050 (BACKLOG.md:104), IR-004 (IDEAS-REGISTER.md:34), standing rule IDEAS-REGISTER.md:574.
  - Audition: HV-053 browser preview to cue/headphones (BACKLOG.md:107); preview player exists (app/src/app.rs:1645 toggle_preview, app/src/engine.rs:2134 preview_step, app/src/outputs.rs:169). Sections analysis planned in V2-055 enrichment layer (BACKLOG-v2.md:74).
  - No row anywhere for a controller-driven audition-then-tag loop, a progress counter, or set-role values (opener/builder/peak/closer/tool/bridge); the role tag set is just MyTag content.

## 4. Cue convention templates with batch apply and deviation audit (partly_covered)

Define one cue scheme (slot, section, colour, label), apply it in batch to selected tracks without touching hand-placed cues, and get an audit list of tracks that break the scheme (missing slot, off-grid cue, duplicate cue).

- Place: v2 roadmap stage with Crate prep, after V2-030, V2-032 and V2-033 (about stage 4, next to crate-stage4-plan). Do not build it before them. As a first slice it can be folded into V2-032 as 'slot-based rule set plus audit'. It does not belong in Harvesta 1.1 or 1.2: v1 is Traktor parity and it needs section data that does not exist yet.
- Size: M (L if automatic section detection is built as well). The audit and slot templates on top of V2-032 are about S to M. Automatic section detection is the large, unplanned part.
- Builds on: app/src/grid.rs:6 (CueType) and :61-70 (CuePoint with hotcue slot and name; a colour field would have to be added); app/src/collection.rs:1318-1328 (cue read and slot parse) and :1222 (kind/hotcue match on write), plus library::Entry::cues for per-track storage; app/src/grid.rs beat grid (the 'off the grid' check); V2-032 (rule engine, preview, never-overwrite), V2-030 (section labels as the source), V2-021 (backup before batch)
- Evidence:
  - reference/requirements/BACKLOG-v2.md:68 V2-032 Rule-based auto cues (parked, M): generates hot/memory cues from rules (first downbeat, every 32 bars, phrase starts), with preview and no overwrite by default; depends on V2-030.
  - reference/requirements/IDEAS-REGISTER.md:41 IR-011: rekordbox-style learn-from-a-cued-playlist and never-overwrite, attached to V2-032. Covers the batch-place-and-leave-hand-cues-alone half.
  - reference/requirements/BACKLOG-v2.md:66 V2-030 Phrase labels, manual (parked, L): Intro/Verse/Build/Drop/Breakdown/Outro as sections; imported rekordbox PSSI phrases are the only automatic source. No automatic section detection is planned anywhere.
  - reference/requirements/BACKLOG-v2.md:69 V2-033 Mix-in/mix-out markers and countdown (chosen, M): only two cue types.
  - reference/requirements/BACKLOG-v2.md:59 V2-021 backup before batch jobs and auto-cue runs: the safety net for batch apply already exists in the plan.
  - reference/requirements/ROADMAP.md:351 lists V2-030 and V2-032 on the parked list.
  - No match for cue scheme, per-slot template, colour-per-slot or an audit of slot violations in BACKLOG, BACKLOG-v2/v3, IDEAS-REGISTER, ROADMAP, MODULES-v2 or feature-candidates-2026-11-16.md. B7 (feature-candidates:29) is the only mix-point-related candidate.
  - Code: app/src/grid.rs:61-70 CuePoint has kind, pos, len, name, hotcue slot 0..7 but no colour field. Hot cues are read from the collection at app/src/collection.rs:1318-1328.

## 5. Gig bundle: verified offline sync between prep machine and gig laptop (partly_covered)

Pack the chosen playlists with their audio and library data into a hash-checked bundle, carried by USB stick or LAN cable. The gig laptop shows what will change, applies it with an undo snapshot, verifies every file, and can lock the library for the night.

- Place: v2 roadmap stage 4 (with V2-085, which is already there and needs the same record model, rev counters and Crate). Extend V2-085 and V3-010 rather than add a new feature: the one-way hash-verified bundle with dry-run diff, rollback and seal fits v2 stage 4 as the transport for V2-077/V2-085; the return merge of gig-laptop edits stays v3 (V3-010). Not suitable for 1.1 or 1.2 because Harvesta 1 has no record model with rev counters; a minimal v1 variant (hash-verified copy of a playlist's files plus collection export) could be done in 1.2 if the user wants it sooner.
- Size: M for the one-way verified bundle (manifest, dry-run diff, snapshot, verify, seal) on top of V2-085; L only if the return merge is included (that part is V3-010)
- Builds on: app/src/update.rs:257 and :331 (Sha256 hashing and checksum verify already used for release downloads; reuse for the manifest); app/src/collection.rs:898-990 backup_dir/backup_collection (rotating collection snapshots; base for the pre-apply rollback snapshot); app/src/safe_write.rs:20 write_atomic with keep_backup (atomic writes, no half-copied files); app/src/browser_logic.rs:1508 export_list(copy=true) with check_outside (copies a playlist's audio files to a destination, refuses music folders; base for the file copy); app/src/datafolder.rs:468-470 and :623-639 read-only handling (base for the seal); app/src/pregig.rs:948 pre-gig check (place to surface a 'seal differs' warning, HV-049)
- Evidence:
  - BACKLOG-v2.md:121 V2-085 Gig library copy (chosen): frozen read-only copy of the library for the gig, prep edits merge back later. Covers the freeze/seal and merge idea, but on one machine.
  - specs/crate-record.md:123-135 section 1.5: gig copy via SQLite backup, integrity check and record count, read-only open, merge as in 1.4. Open question Q4 at line 930. Line 230: every table has rev and modified_at to make backups, gig-copy merges and, in v3, sync possible. Line 130 names a library file synced from another laptop as a threat.
  - BACKLOG-v3.md:54 V3-010 Crate across machines: prepare on one, play on another. One-way hand-over in v2 (V2-077 export packs), two-way return of gig-laptop edits decided in v3 (user 2026-11-15: 'Yes, two-way in v3'); matched by stable uid and fingerprint, works offline, sync log.
  - BACKLOG-v2.md:114 V2-078 Set check: per-track file present, analysed, grid checked, cues, stems, Trellis blocks, loudness (readiness check, not a file-hash check).
  - BACKLOG-v2.md:59 V2-021 automatic DB backup/snapshot before migrations and batch jobs with one-click restore (the rollback part).
  - BACKLOG-v2.md:55 V2-017 track identity by content fingerprint plus path (the matching key a bundle needs).
  - MODULES-v2.md:400 module manager can export a setup as one bundle and install it from a file on the offline laptop (software only, not music or library). specs/delivery-approach.md:112 gig laptop offline, updates arrive by copy.
  - BACKLOG-v2.md:153 and IDEAS-REGISTER.md:47 (IR-017): cloud library sync rejected for offline gigs, so rekordbox-style cloud sync is out of scope; a local/LAN/USB bundle is consistent.
  - IDEAS-REGISTER.md:530 V2-085 from IR-052; ROADMAP.md:329 puts V2-085 in stage 4.
  - Not found anywhere: audio-file hash manifest, delta bundle with dry-run diff (new/changed/removed), post-apply hash verification of every file, copying only the set's audio files (V2-085 shares blobs on one machine), USB/LAN transport. Not in app code either: app/src has only update.rs sha256 for releases and collection.rs:975 backup_collection (20 file copies).

## 6. Loudness and clipping coach for the next track (partly_covered)

Shows how much louder or quieter the loaded track is than the playing one and the DB2 trim to turn, with a latching clip marker and a dBTP peak reading on the deck outputs.

- Place: Harvesta 1.2 for the loudness-difference and suggested-trim readout (small, pure UI on existing auto_gain_db); the latching clip marker and dBTP meter in 1.2 too if it stays on deck/pre-mixer signals. Caveat for the user: in External mode the app only sees each deck's pre-DB2 signal, so 'master peaks' means the deck outputs, not the club master; the part that watches the real master needs the DB2 master back into an input (an input meter, else not feasible without new hardware). Stage 6 (Crate, mix report) is the wrong home since this is live perform.
- Size: S to M (trim advice + latching deck clip about S; dBTP meter reusing HV-105 about M)
- Builds on: app/src/library.rs:787 auto_gain_db / :841 gain_for_loudness / :893 traktor_loudness (stored per-track loudness); app/src/engine.rs:227 Deck.auto_gain_db and :985,1672 the existing per-block peak levels read by the UI; app/src/ui_main.rs:871-892 deck auto-gain readout (place for the 'vs playing deck' dB and suggested trim); app/src/ui_master.rs:23-25,770-791 CLIP threshold/hold logic (extend to a latching, acknowledgeable marker); HV-105 true-peak code in the limiter (mixer.rs / orig_dsp.rs) for the dBTP reading
- Evidence:
  - app/src/library.rs:782-893: traktor_loudness, gain_for_loudness, auto_gain_db; stored loudness analysis already exists (HV-051 imports loudness; library.rs:938 result_of gain_db)
  - app/src/engine.rs:227,1632-1635: per-deck auto_gain_db; app/src/ui_main.rs:871-892: deck shows the auto-gain dB value (Traktor-style auto-gain display, no 'vs playing deck' diff)
  - app/src/ui_master.rs:23-25,770-791: CLIP indicator + dBFS meter, but only for the recorder External Input (HV-075), fixed 2 s hold, not latching, not master/deck
  - reference/parity/features.json: mixer.channel_meter (per-channel clip, done), gain.clip_limiter (master limiter, 'Master bus not used externally'), gain.autogain (done)
  - BACKLOG.md:161 HV-105: true-peak measurement in the limiters, built (7fcfea3) - covers internal limiter true peak, not a dBTP readout
  - BACKLOG-v2.md:114 V2-078 Set check: 'loudness known' per track - only an analysed yes/no, no trim advice
  - BACKLOG-v2.md:132 V2-104 Mix report: 'loudness step' per transition, reported after the mix, not live (feature-candidates-2026-11-16.md:24)
  - IDEAS-REGISTER.md:103 IR-063 loudness code for Crate editor only; ROADMAP.md:206 decision: DB2 standard position, trim set so as not to clip the master (user sets by hand)
  - No grep hit anywhere for dBTP, latching clip, or trim suggestion

## 7. Grid and key suspect queue with fast review (partly_covered)

After analysis, rank every track by how doubtful its grid and key look (tempo drift, half/double ambiguity, weak beat phase, key disagreement) and walk the worst ones in a review queue, auditioning start, middle and end with a click and accepting and locking, nudging or halving/doubling each before the next loads.

- Place: Harvesta 1.2, alongside HV-123 (dynamic grid, drift flags from HV-102), as a minimal version. It is a 'suspect' reason in the HV-112 Preparation list plus a 'next suspect' key/X1 action, scored from signals already computed (tempo drift, octave ambiguity, onset-phase confidence), with accept and lock, nudge, and halve/double using existing grid tools. It belongs in 1.2 because the drift signal only exists once HV-102/HV-123 land, and 1.1 is already fixed (A1-A5, HV-101). The full multi-detector scoring, with a second key detector and the 'no clear beat breakdown' signal, goes to v2 stage with V2-036/V2-055 (enrichment-layer quality levels) and Crate.
- Size: M (S-M for the 1.2 minimal queue on existing signals; M-L if the second key detector, breakdown detection and snippet audition with click overlay are included)
- Builds on: app/src/track.rs:671-678 (analyse / analyse_with) and :869 (detect_key); app/src/track.rs:21-45, :823 (BPM-range octave choice, half/same/double); app/src/autogrid.rs (onset function, exact tempo and first beat) and app/src/grid_verify.rs and grid_exp.rs (onset and grid-against-onsets estimators that can give a phase-confidence number); app/src/ui_deck.rs:1547 (halve/double BPM of a grid zone); app/src/browser_logic.rs:1252 analyze_entries and app/src/library.rs:945 analyse_all (batch analysis, where a score would be stored); app/src/pregig.rs:598 analysis_item (Pre-gig Check); HV-112 Preparation list (BACKLOG.md:168) as the queue UI; app/src/x1.rs and keyboard.rs (Ctl actions, X1 button mapping)
- Evidence:
  - BACKLOG.md:158 HV-102: tempo misses on 9 of 216; drift flags (constant-regions check) 'moved to 1.x' and feed HV-123 stage 1.2a. The drift signal is planned, but only as a flag, not a score or a queue.
  - BACKLOG.md:179 HV-123 and specs/dynamic-grid-1.2.md:37 (Auto suggest: '~' tempo flag in the browser plus a re-analyse offer, only on the user's yes). That is one signal and one prompt, not a ranked queue.
  - BACKLOG.md:168 HV-112: the Preparation list lists songs by reason (not analysed, missing tags, stems queued). It has no quality or confidence reasons and no review flow. It is the natural home for new 'suspect' reasons.
  - BACKLOG.md:103 HV-049: Pre-gig Check item 5 only verifies that tracks are analysed, not whether the grid or key is trustworthy.
  - BACKLOG.md:157 HV-101: the hybrid key detector is primary (ROADMAP.md:112-113, 192). There is a single detector at 74-77 % agreement with Traktor, so 'two key detectors disagree' has no second detector in v1 except the in-house fallback (track.rs:869 detect_key).
  - BACKLOG-v2.md:72 V2-036 Grid management overhaul (research first), :73 V2-037 beat normalisation, :74 V2-055 track enrichment layer with 'a quality level' per pass. These are the 'planned beat-grid overhaul' and the natural v2 home for confidence scores.
  - BACKLOG-v2.md:70 V2-034: grid and cue editing extras (halve/double, undo, lock) merged into V2-036. IDEAS-REGISTER IR-010/IR-026 (grid lock, re-analysis skips locked) and IR-148 (compare our grids with other apps' grids as an objective check).
  - Code has the pieces but no confidence score: track.rs:21-45 and :823 (BPM range Automatic picks the octave from half, same or double), autogrid.rs (fine onset-based grid), ui_deck.rs:1547 (per-zone '/2' halve BPM button). There is no confidence, suspect or review-queue code anywhere in app/src.
  - Grep of BACKLOG, BACKLOG-v2, IDEAS-REGISTER, ROADMAP and feature-candidates-2026-11-16.md found no confidence-ranked grid or key review queue. A7, A6 and B1-B11 do not cover it. V2-010/V2-106 mention half/double only for search and set-arc flags.

## 8. Handover mode for changeovers and back-to-back sets (partly_covered)

A Handover button saves the current profile, loads a clean second one (own crates, history and gain notes, from a stick), splits the set log in two and counts down to the changeover, all without stopping the playing decks or the output.

- Place: v2 roadmap stage with the Crate and gig-profile work (IR-052 / V2-077 area), not 1.1 or 1.2. Reason: the live swap of collection, History and crates under playing decks needs the data paths to be switchable at run time, which the one-fixed-data-dir code does not allow. The deck-state-as-commands rule (V3-011) is also not in place yet. In 1.1, only HV-127 (timer) and HV-126 (tracklist) give the useful pieces, and a 'split History here' marker could ride on HV-126/HV-133.
- Size: L
- Builds on: app/src/rig.rs:449-513 (named profile files saved in the data folder, parse/serialise pattern); app/src/collection.rs:895 collection_file() and :952 history_live_file() (all paths derive from a single data dir, so a second profile means parameterising these); app/src/library.rs:293 data_dir(); app/src/browser_logic.rs:401-427 (collection and live History written on a worker thread; save-state step); BACKLOG.md:185 HV-127 set timer (reuse for the changeover countdown)
- Evidence:
  - No profile swap exists in code. app/src/rig.rs:449-513 'rig profiles' only save sound/routing/mappings per rig (HV-085), not libraries, history or gain notes. library.rs:293 data_dir() and collection.rs:895 collection_file() give one fixed collection/data folder.
  - BACKLOG.md:185 HV-127 Set timer (A2): set start/end time, header shows time left. Covers the 'big timer until changeover' piece (1.1).
  - BACKLOG.md:184 HV-126 recording tracklist + .cue + markers (1.1); BACKLOG.md:191 HV-133 sampled session log (1.2). Cover the set-log/cue-tracklist piece but not 'marked in two parts'.
  - BACKLOG-v3.md:55 V3-011 Standby laptop: second laptop follows deck state over Combine Link and takes over when the mixer USB cable is moved. The closest changeover aid; a different mechanism (two laptops, not two profiles on one) and v3.
  - IDEAS-REGISTER.md:92 IR-052 gig profile (separate settings and database per use, frozen read-only library), candidate V2-085. Covers the 'own profile / clean database' idea without live swap.
  - MODULES-v2.md:149: user said multi-DJ mixing is by each DJ bringing themselves in and out; no handover control wanted (for the multi-DJ module).
  - BACKLOG-v2.md:221 / ROADMAP.md:250: stick hand-over of the library is the one-way V2-077 pack (Crate), not a profile swap.
  - grep for handover/changeover/b2b/second profile/per-DJ across app/src and reference/requirements found no row describing the whole feature.

## 9. Gig-day audio chain watchdog with safe-device fallback (partly_covered)

Make the existing automatic sound-card reopen more visible and complete: a status light with a glitch count and a per-gig list of every dropout (time, kind, length), plus decks that carry on at the right place and a reopen right after the laptop wakes from sleep.

- Place: Harvesta 1.1 as a small slice: (a) decks resume at the position they would have reached (optional, per setting; default may stay 'stopped position' since a gap of about a second matters little), (b) OS sleep/wake detection that triggers an immediate reopen, (c) a more visible status light with glitch counter and a per-session glitch list (time, kind, silent ms) in Help > Devices, with a cause hint. The rest (xrun counter, overload indicator, flight recorder) is already in V2-053 and stage 2, so do not duplicate it. Not v1.0: v1 is feature-frozen to the BACKLOG and the user said no 1.1 work before v1 ships.
- Size: S to M (small: the reopen, events and log already exist; the new parts are position resume, sleep/wake hook, status light and a glitch list view)
- Builds on: app/src/audio.rs:1637-2120 (supervisor, lose(), backoff, reopen, set_status/set_banner at :2009-2028); app/src/audio.rs:1353-1370 (error classification incl. Xrun, DeviceNotAvailable, RateChanged); app/src/audio.rs:2394, :2451 (device_lost / device_reopened events with silence time); app/src/health.rs:3, :82, :218 (per-session health log, xrun counter, event()); app/src/pregig.rs:212-214 (per-device loss/recovery/failed-open tallies from the health log); app/src/ui_master.rs:396-402 and app/src/app.rs:887-897 (existing audio indicator and audio_status text); app/src/rt.rs:332 catch_up() (position-advance logic to reuse for outage catch-up); BACKLOG.md HV-046 Devices page (health view), HV-072 (return-to-sound timing)
- Evidence:
  - app/src/audio.rs:5 and :1637: supervisor notices a lost or silent device and reopens it (or the default output) with backoff; audio.rs:2086-2120 lose() closes streams, sets RECONNECTING status and a banner, logs the event
  - app/src/audio.rs:1353-1370: stream error classification already covers Xrun (stats.xruns), DeviceNotAvailable and 'Sample rate changed' (RateChanged); app/src/health.rs:82 xruns counter; health.rs:3 and :218 per-session JSONL health log in logs/health-YYYYMMDD-HHMMSS.jsonl
  - app/src/audio.rs:2394 and :2451: device_lost and device_reopened events with timing; app/src/pregig.rs:212-214 counts losses, recoveries and failed opens per device
  - BACKLOG.md HV-023 (auto reconnect in background without a power cycle), HV-037 (port cycle reset), HV-038 (cable pull: wait quietly, banner, sound back within 2 s, wrong-rate open counts as device absent), HV-072 (db2_present event, return-to-sound time), HV-032 (stalls closed after two clean 3 h runs), HV-034 (200-reopen leak test), HV-036 (own DB2 driver with watchdog), HV-043 (keep-awake, no sleep during playback)
  - BACKLOG.md HV-046 (Help > Devices page: live health, 24 h of dropouts, stalls and recoveries, one-click reset) and HV-049 (Pre-gig Check, written to health log)
  - app/src/ui_master.rs:396-402: a speaker indicator in the top bar coloured blue/orange/red with a tooltip of audio_status (app.rs:669, :887-897); not a prominent persistent status light and no glitch count
  - specs/stage1-engine-and-api.md:335 and protocols-v2.md:314 (review F14): engine frame counter continues across reopen, epoch raised at each reopen, beat-based commands re-resolved at a reopen (v2 engine)
  - BACKLOG-v2.md V2-053 (parked): overload/xrun indicator with count, plus slow-UI watchdog; IR-048; stage 2 (ROADMAP.md:302) Console health panel and flight recorder (specs/stage2-console.md:96, :153, :302) cover xruns, stalls, stream errors, reopens with times
  - IR-161 (IDEAS-REGISTER.md:292): defined behaviour on underrun, flight recorder logs it (Combine Link only)
  - Gap: lose() takes the engine back and closes the stream, so decks resume where they stopped, not where they would have been had the music kept running. rt.rs:332 catch_up() only compensates UI-to-audio command latency, not outage time. No code handles OS sleep/wake (no WM_POWERBROADCAST or resume handling found; HV-043 only prevents sleep). No per-gig log view or cause hint (cable, port, power) in the UI.

## 10. Set loudness map with stored trim values (partly_covered)

Show a playlist as a loudness and true-peak headroom bar chart in set order, flag big jumps between neighbouring tracks, let you accept a suggested trim per track that Harvesta applies as deck gain, and list tracks likely to clip when the DB2 EQ is boosted.

- Place: Fold the set-level view into V2 stage with V2-078 Set check (set-order loudness column, step flags, accept-trim, clip-risk list), with the LUFS/true-peak measure shared with V2-104 and V2-074. The stored per-track trim itself could ship earlier as a small Harvesta 1.2 item (an editable gain offset on top of auto-gain, next to Restore AutoGain), but the map belongs with the Set check because that page already lists playlist tracks and 'loudness known'. Not 1.1: v1 is Traktor parity and Traktor has no set view; stage-0 risk is low but it needs a new measure (LUFS plus true peak per track) that does not exist.
- Size: S to M (S for the view on top of an existing measure; M with the new LUFS/true-peak analysis and EQ-boost clip-risk model)
- Builds on: app/src/library.rs:787 auto_gain_db / :893 traktor_loudness (per-track loudness, no LUFS yet); app/src/library.rs:930 result_of / AnalysisResult.gain_db (per-track stored analysis value); app/src/engine.rs:1632 External-mode auto-gain pre-gain path (where a stored trim would be added); app/src/collection.rs:1442 LOUDNESS import field; HV-105 true-peak work (limiter only) and V2-078 Set check page as the home for the view; IR-063 libebur128 candidate for a real LUFS/true-peak per-track measure
- Evidence:
  - app/src/library.rs:787-793 auto_gain_db, :893 traktor_loudness, :841 gain_for_loudness: per-track loudness-based gain exists, matches Traktor to 0.32 dB (BACKLOG.md HV-016, line 70)
  - app/src/library.rs:930-938 result_of stores gain_db per track in AnalysisResult; app/src/engine.rs:227 auto_gain_db, :1632-1634 applies it as pre-gain in External mode when Enable Autogain is on (so Harvesta already feeds the DB2 a levelled signal)
  - reference/parity/features.json:3073 gain.autogain and :5271 pl.restore_autogain (Restore AutoGain resets an edited gain; keyboard.rs:226/349)
  - BACKLOG.md:163 HV-105: true-peak limiter measurement, built (7fcfea3), measures the limiter only, not a per-track stored value
  - BACKLOG-v2.md:114 V2-078 Set check lists 'loudness known' per track, no values, no step flags, no trims
  - BACKLOG-v2.md:132 V2-104 Mix report: 'loudness step measured on the recording' after the mix, and notes only traktor_loudness exists (no LUFS/K-weighting); a loudness measure is part of that work
  - IDEAS-REGISTER.md:103 IR-063: libebur128 (EBU R128) is the first candidate for Crate editor loudness / normalise-to-target (V2-074)
  - BACKLOG-v2.md:156: auto-gain per track is treated as Traktor parity already covered
  - No row or code found for a set-order loudness bar chart, neighbour step limit, stored per-track user trim suggestions, or EQ-boost clip-risk list

## 11. Dark-booth display profiles and glare-safe controls (new)

Display profiles for a dark booth (deep-dim red or amber, high-contrast daylight, colour-blind-safe warnings, optional big-type deck readouts) that switch with one key on the X1 or keyboard, so the laptop screen never blinds the DJ or becomes unreadable.

- Place: Harvesta 1.1 (first cut: colour profiles plus a one-key brightness step), after 1.0 ships. It needs a central colour-token layer, which HV-111 skins as files and v2's design-token work (design-system-note.md) also want, so do it once and reuse it. Big-type mode is a good 1.2 add-on, because it touches deck layout, which HV-064 pins to Traktor. The default profile must stay pixel-identical to Traktor (HV-064), so everything is opt-in. Not a v1.0 item, since the whole backlog is Traktor parity and this adds no parity.
- Size: M. The profile switch and brightness step are S, but the work is moving about 100 scattered Color32 constants into a token table, then testing the screen in each profile and a colour-blind check on the warnings. Big-type mode is a separate S to M.
- Builds on: app/src/app.rs:377 (single place where egui Visuals and style are set; a profile would re-apply them with ctx.set_style); app/src/widgets.rs:13-24 (central colour constants GREEN, PRELISTEN, TEXT, TEXT_DIM to turn into profile-driven values); app/src/ui_devices.rs:87, app/src/ui_rig.rs:19, app/src/ui_x1map.rs:38 (separate WARN and RED constants to unify and make colour-blind-safe); app/src/x1.rs:44 and app/src/x1.rs:1604 (the X1 LED brightness path and per-unit LED brightness array, for the X1 one-key step; the one-key step could also dim the X1 LEDs); app/src/ui_x1map.rs:384-386 (LED brightness settings UI) and the shared X1 mapping and hotkey code (for the one-key binding); HV-111 skin.rs loader (BACKLOG.md:167), if profiles are later shipped as files
- Evidence:
  - No screen-brightness, night/dim, high-contrast, colour-blind, big-type or UI-scale feature exists in the code. app/src/app.rs:377 sets egui::Visuals::dark() once at startup with fixed greys.
  - Colours are hard-coded constants with no theme layer: app/src/widgets.rs:13-24 (GREEN, PRELISTEN amber, TEXT, TEXT_DIM), ui_devices.rs:87 and ui_rig.rs:19 (WARN), ui_x1map.rs:38 (RED), wave.rs:485 (WARN_RED). Roughly 30 or more raw Color32 uses sit in ui_browser.rs, ui_master.rs and setup.rs.
  - The only 'brightness' hits are X1 LED brightness (x1.rs:44, ui_x1map.rs:384-386, a Traktor parity setting, HV-008 family) and waveform stripe brightness (wave.rs:648-693, HV-077). Neither touches the screen.
  - Plans: grepping BACKLOG.md, BACKLOG-v2.md, IDEAS-REGISTER.md, specs/feature-candidates-2026-11-16.md, MODULES-v2.md and ROADMAP.md for night, booth, glare, colour-blind, high-contrast, big-type and accessibility found nothing on this idea (the 'night' hits are overnight test runs). features.json has no display-profile row; it only has layout rows (setup.layouts.*).
  - Adjacent only: HV-111 (BACKLOG.md:167) skins as files, a skin.json plus picture layers, first used for the HV-108 Vinyl skins. It is a loader and format that colour profiles could ride on, but its scope is picture skins, not colour or brightness profiles.
  - Adjacent only: HV-015 (BACKLOG.md:71) Decks Layout and HV-057 (BACKLOG.md:113) browser font choice are parity items. HV-064 (BACKLOG.md:120) requires pixel-for-pixel Traktor match, so the default profile must stay identical to Traktor and the new profiles must be opt-in.
  - specs/design-system-note.md:45-48 and :119 list the design tokens (BRIGHT, DECK_TEXT, MUTED, DIM; amber). This is the token inventory a profile would remap, but the code has not centralised it.
  - The user's rule (ROADMAP.md, 16 Nov decision 1) lifted the visual-design pause for tokens, fonts and components. This allows token work and does not conflict with it.

## 12. Auto trim to target level for the incoming deck (suggest, never force) (partly_covered)

A small readout on the incoming deck shows the dB gap between its analysed level and the playing deck's, with one press to apply that trim, ignore it, or pin a fixed target level, and it never changes the gain by itself.

- Place: Harvesta 1.2. It is a small addition on top of the finished HV-016 autogain work. It must not change the Traktor-parity default, and the user's rule is that user-stated behaviour wins over parity, so it is added as an opt-in suggestion. It is not v1.0 scope.
- Size: S
- Builds on: app/src/mixer.rs:456-476 (on_load, autogain_loaded, gain_knob_for_db) for setting the knob from a dB value; app/src/library.rs:787-841 and 893 (auto_gain_db, gain_for_loudness, traktor_loudness) for the stored loudness and gain; app/src/engine.rs:227 and 1630-1636 (Deck.auto_gain_db and the External-mode pre-gain); app/src/ui_browser.rs:353 (restore_autogain, pl.restore_autogain in features.json:5271) for the 'restore the analysed value' pattern the accept/ignore action can mirror
- Evidence:
  - app/src/mixer.rs:456-476: on_load sets the deck GAIN knob to the track's analysed gain at load, and autogain_loaded re-applies it. This is Traktor Auto Gain (parity), forced rather than suggested.
  - app/src/library.rs:787-841 and 893: auto_gain_db, gain_for_loudness and traktor_loudness give a stored per-track loudness and gain, within 0.32 dB of Traktor on average (BACKLOG HV-105 text).
  - app/src/engine.rs:227 and 1630-1636: Deck.auto_gain_db is stored per deck. In External mode, with autogain on and EQ+GAIN off, the pre-gain is the analysed gain.
  - reference/parity/features.json:3073 gain.autogain is the Traktor parity row. BACKLOG.md:132 (HV-075, 'no auto-gain' on the recorder) and BACKLOG-v2.md:156 (auto-gain covered by Traktor 4 parity) are different things.
  - BACKLOG HV-016 and audit-HV-015-016.md:81-101 cover the Enable Autogain preference.
  - No row in BACKLOG, BACKLOG-v2, BACKLOG-v3, IDEAS-REGISTER, MODULES-v2 or ROADMAP covers a dB delta between the incoming and playing deck, a one-press match, or a fixed target level. Grep for level match, gain match, level jump and gain delta found nothing.
  - specs/feature-candidates-2026-11-16.md B2 and V2-104 (BACKLOG-v2.md:132) record a loudness step only after the fact in the Mix report. They do not suggest a trim live. HV-075 says Traktor's single GAIN knob is kept, with no auto-gain on the recorder.

## 13. Trouble scanner: full-decode audit of files and playback cost (partly_covered)

A read-only background scan in Crate that decodes every file in a playlist end to end on the gig laptop, flags broken, fake-lossless, clipped, DC-offset, silent or slow-to-load files, and shows the warnings per track in the set check.

- Place: Crate, v2 stage 4 (library and playlist page), as an extra pass of V2-078's 'get it ready' run. Reasons: it is a background pass over a playlist, and V2-078 is the display surface. The tracks-only checks were already allowed earlier. It must be read-only and never run while a deck plays. The cost timing only means something on the Yoga. A cut-down '1.2 pre-gig music check' (only truncated or undecodable files, plus load time and RAM per track on the Yoga, reusing decode_file) could ride with HV-049 if the user wants it before v2. Do not treat it as a stage 9 item.
- Size: M (decode pass and the content flags S to M; per-machine timing and baseline S; set-check wiring S). If cut down to a 1.x check, S.
- Builds on: app/src/track.rs:478 decode_file / :498 decode_file_on / :594 decode_file_seq (full decode, error path returns Err(String)); app/src/track.rs:193 open() and :183 header-only length read; app/src/track.rs:1240 decode_speed and :1257 decode_memory tests (existing timing and memory measurement approach); app/src/pregig.rs:946 run_with / Probes: pass, fix and note report pattern and health-log output to copy; BACKLOG-v2.md:114 V2-078 set-check page as the display surface; BACKLOG-v2.md:53 V2-015 and V2-017 content fingerprint for caching results per file
- Evidence:
  - reference/requirements/BACKLOG-v2.md:114 (V2-078 Set check): per-track present, analysed, grid, cues, stems, Trellis blocks, loudness, plus running time, duplicates and never-played (feature-candidates-2026-11-16.md B8). It never decodes a file to its end, and has no lossy-transcode, clipping, DC, silence or decode-cost checks.
  - reference/requirements/BACKLOG-v2.md:53 (V2-015 missing-file manager) and :54 (V2-016 duplicate finder): the 'present but broken' case the proposal targets is not covered.
  - reference/requirements/ROADMAP.md:332: V2-078 is placed at stage 9 ('Checks everything a gig needs'), with a note that tracks-only checks are useful earlier. It is chosen, so it is a natural host.
  - reference/requirements/BACKLOG-v2.md:110 (V2-074): Crate loudness analysis via libebur128 (IR-063) is a candidate. Related, but it is not a decode audit.
  - reference/requirements/BACKLOG.md:103 (HV-049) and app/src/pregig.rs:1-7: a pre-gig check exists for the rig only (DB2, power, disk, analysis cache). It does not check music files.
  - app/src/track.rs:478 decode_file: Harvesta decodes the whole file into RAM as f32 (Decoded struct at track.rs:223). Seek cost is therefore nil after load. The real playback costs are load time and memory, and track.rs:1240 (decode_speed test) and :1257 (decode_memory test) already measure these.
  - app/src/track.rs:183-193: a header-only duration read and the symphonia open helper exist. No code anywhere flags fake-lossless, DC offset, clipping or truncation (grep of app/src found nothing); app/src/stems.rs:1320 only handles DC offset inside stem separation.
  - No match in BACKLOG.md, BACKLOG-v2.md, BACKLOG-v3.md, IDEAS-REGISTER.md or features.json for a full-decode audit, fake-lossless detection or decode-cost timing.

## 14. Thermal and power sentinel with automatic load shedding (partly_covered)

A thermal and power watcher that shows a small gauge and, when the laptop heats up, throttles or goes onto battery, drops optional work in a stated order (waveform quality, animation, background analysis, stem preview) before the sound can break up, tells you what it did, and flags repeat hot spots in the log.

- Place: Harvesta 1.2, as a slice after the sampled session log (B1) and the 1.1 items. Reason: v1 is frozen until every BACKLOG row is done, and 1.1 is already chosen. The Yoga is the minimum-spec machine, so it fits 1.x. Part of it, a gauge and a log of throttle events, could go into 1.1 cheaply as an extension of the DJ power mode Battery feature. Staged shedding that touches the engine's audio path needs the Yoga hot-booth test first. The v2 overload indicator (V2-053 / IR-048) should be merged with this at stage 2.
- Size: M (gauge, log and battery shedding: S; real thermal and clock read plus the ordered shed ladder and a Yoga test: M)
- Builds on: app/src/djmode.rs:661-690 (5 s battery poll, on_battery(), health event on change) and the backend trait at djmode.rs:404-412 and 1157-1160 (add a thermal/frequency read behind the same fake-able trait, tested like the rest); app/src/health.rs:118 (callback busy/cpu/cycles: the trigger signal, so shedding follows measured audio headroom as well as temperature); app/src/health.rs:218 (event log for 'what it did' and the repeat-throttling hot-spot record); Existing optional work to shed: stems preview (stems_load, HV-084/085 area in BACKLOG.md:136-141), background analysis (HV-021 cache), waveform/animation settings
- Evidence:
  - app/src/djmode.rs:55,96,155,664-690,1157-1160: DJ power mode (HV-088) already has Feature::Battery: charger status read every 5 s via GetSystemPowerStatus, a clear warning over the decks, and a health-log event on change. It sheds nothing.
  - app/src/djmode.rs:159: Feature::CpuMin pins the minimum processor state to 100% (prevents the clock ramp, not thermal throttling). HV-088 row at BACKLOG.md:144; HV-125 at BACKLOG.md:181.
  - app/src/health.rs:118,218: per-callback busy/cycle/cpu stats and a health event log. The audio-side signals needed to detect trouble exist; no temperature or clock-frequency reading was found (grep of app/src for thermal/throttl/temperature: no hits).
  - BACKLOG.md:141: the Yoga run was slower (CPU 1.35x, OpenVINO 1.17x), 'probably throttling', and the app logs fps every 10 s. This is the only mention of throttling as a cause and no row acts on it.
  - BACKLOG.md:86,95: thermal/SMI named only as stall suspects in the soak analysis (HV-041/043 area). Nothing is planned to read thermal state.
  - BACKLOG-v2.md:98 V2-053 and IDEAS-REGISTER.md:88 IR-048: overload indicator and slow-loop log. This is detection of audio overload after the fact, parked, with no shedding.
  - feature-candidates-2026-11-16.md:23 and ROADMAP.md:209: sampled session log (B1) decided for 1.2. It could carry the hot-spot record.
  - No existing row covers load shedding, a temperature or clock gauge, or a hot-spot alert (keyword searches of BACKLOG, BACKLOG-v2, IDEAS-REGISTER, ROADMAP, feature-candidates). features.json has no match: it is not a Traktor feature.

## 15. Lock mode (fat-finger guard) for critical controls (partly_covered)

A hold-to-arm Lock mode that makes deck load, delete, cue and loop set on the playing deck and window-close keys show a brief notice instead of acting, with an optional second tier that also freezes the playing deck's tempo and sync.

- Place: Harvesta 1.1. The load-only-stopped part is already done for parity (HV-017, HV-068). The extra guards (delete, loop and cue set, close keys) go beyond Traktor, so they are not a v1 parity item. The pattern exists, so it is cheap and fits 1.1. The tempo/sync second tier touches the engine and the X1 mapping, so keep it as a follow-on. Not a v2 stage item.
- Size: S for tier 1 (one gate function plus a hold-to-arm toggle, and a notice on blocked controls). M if the tier-2 tempo/sync lock and X1 button coverage are included.
- Builds on: app/src/app.rs:1287 (request_load guard pattern, with the refusal message via self.message); app/src/app.rs:1349 and app/src/app.rs:1430 (other load guards to route through the same gate); app/src/app.rs:1767 and app/src/app.rs:2214 (pref plumbing and save); app/src/browser_logic.rs:1337 and app/src/browser_logic.rs:1442 (delete entry points to gate); app/src/app.rs:957 and app/src/app.rs:1104 (close paths to gate); app/src/ui_prefs2.rs:927 (prefs test pattern)
- Evidence:
  - app/src/app.rs:1287 request_load refuses a load onto a playing deck when prefs.loading_only_stopped is set; same guard at app.rs:1349 (load to other deck) and app.rs:1430 (end of load); pref at app.rs:1767, saved at app.rs:2214 and app.rs:2376
  - app/src/visual_tests.rs:1053 tests that a playing deck refuses, at request and at end of load
  - reference/parity/features.json:12058 prefs.loading.only_stopped, status done, gig_critical true ('safety against wrong loads from the X1/keyboard')
  - BACKLOG.md HV-068 (line 125): loading onto a playing deck works when the option is unticked, from X1, keyboard and mouse
  - No code or plan found for: a hold-to-arm lock, guarding delete, loop/cue set on the playing deck, tempo/sync lock, or window-close keys. Grep of BACKLOG.md, BACKLOG-v2.md, ROADMAP.md, IDEAS-REGISTER.md, MODULES-v2.md, feature-candidates-2026-11-16.md for lock mode, fat finger, accidental and load lock found nothing relevant (IDEAS-REGISTER:384 'accidental' is about a 6-hour session split, unrelated)
  - Window close is sent via ViewportCommand::Close at app.rs:957, 1104, 2492, 2816 with no quit confirmation found; delete paths at browser_logic.rs:1337 delete_from_playlist and browser_logic.rs:1442 delete_from_collection
  - 'Lock' hits elsewhere in the plans (deck lock, key lock, tempo lock-to-master in MODULES-v2) are different concepts

## 16. Incoming-deck cockpit strip (one glanceable status bar) (partly_covered)

A slim large-type strip above the decks showing, for the incoming and outgoing deck only, the tempo gap, phase offset in ms, a coloured key-relation chip and (once phrase and mix-out markers exist) the bars to the next phrase boundary and to mix-out, with the rest of the screen optionally dimmed.

- Place: Harvesta 1.2, as a reduced version, with the full strip in v2 stage 4 once V2-033 lands. The 1.2 version shows key relation (chip), tempo gap in BPM and phase offset in ms, reusing the 1.1 HV-129 key logic and the A6 and B2 offset and tempo-gap calculations. The phrase and mix-out parts need V2-030 and V2-033 (v2, stage 4, the same stage as B7 rehearsal), so they join later. Reason: the 1.x line is Traktor parity first and the strip is a new, non-Traktor panel. The key, tempo and phase parts have no stored-data dependency, while phrase and mix-out depend on data that does not exist yet.
- Size: M for the reduced strip (key chip, tempo gap, live phase ms, incoming/outgoing pick, dimming option); the phrase and mix-out fields add little once V2-030 and V2-033 exist (S). The full feature is M to L overall.
- Builds on: app/src/grid.rs:414 beats_text and the bars_per_phrase pref (app/src/app.rs:1808) for the bar/beat counting; app/src/ui_deck.rs:563-572 HeaderField::Key / ResultingKey and app/src/widgets.rs:952 key_color for the key readout; transpose_key and resulting_key in grid for the shifted key; app/src/ui_deck.rs:572-574 Bpm / StableBpm fields and engine deck.bpm() / pitch_semitones() (app/src/engine.rs:496) for the tempo gap; app/src/engine.rs:2328 and app/src/rt.rs:1012 phase_gap, plus engine.rs:438 phase() and engine.rs:1115 master_phase(), as the basis for a live phase-offset-in-ms value; app/src/ui_deck.rs:649 phase meter drawing, as the nearest existing cross-deck visual; HV-129 key-match logic (BACKLOG.md:187) for choosing the key relation between the playing and incoming deck
- Evidence:
  - No row, candidate, or code covers the strip itself: grep of BACKLOG.md, BACKLOG-v2.md, BACKLOG-v3.md, IDEAS-REGISTER.md, ROADMAP.md, MODULES-v2.md and specs/feature-candidates-2026-11-16.md for cockpit/incoming/clash/mix-out found nothing for a single cross-deck bar.
  - Mix-out countdown is planned: BACKLOG-v2.md:69 (V2-033, 'deck shows bars until mix-out', status chosen, M, no dependency); IDEAS-REGISTER.md:389-391 (IR-041 cue-next-deck button beside the countdown).
  - Phrase boundary needs phrase data: BACKLOG-v2.md:66 (V2-030 manual phrase labels, parked, L), :67 (V2-031 auto phrase detection, rejected), :68 (V2-032 rule-based cues, parked); IDEAS-REGISTER.md:38 (IR-008).
  - Key relation / key shift is planned for one deck pair: BACKLOG.md:187 (HV-129 key match button, 1.1, new); feature-candidates-2026-11-16.md:14 (A4).
  - Beat offset in ms and tempo gap are only partly planned, inside other items: feature-candidates-2026-11-16.md:16 (A6 beatmatch drill Check shows tempo error and beat offset; HV-131 BACKLOG.md:189), :24 (B2 mix report: beat offset ms, tempo gap, key relation; HV-134 BACKLOG.md:190, V2-104 BACKLOG-v2.md:132). These are after-the-fact reports, not live.
  - Already built, per deck: bars/beats counter with Bars per Phrase pref (app/src/grid.rs:414 beats_text; app/src/app.rs:1808 bars_per_phrase; features.json line 12371 prefs.transport.bars_per_phrase), header Key and Resulting Key fields with key colours (app/src/ui_deck.rs:563-572; app/src/widgets.rs:952 key_color), phase meter (app/src/ui_deck.rs:649; ui_settings.rs:1592 show_phase), BPM and tempo header fields (ui_deck.rs:572-574).
  - Phase gap between two decks is computed only in tests (app/src/engine.rs:2328, app/src/rt.rs:1012), not exposed to the UI; no key-compatibility or clash function exists in app/src (grep found none).
  - No conflict with a decision found: the user mixes by ear and eye on the DB2, and nothing forbids a read-only display. HV-064 (BACKLOG.md:120) pixel-parity with Traktor would require the strip to be optional and off by default; HV-086 (BACKLOG.md:143) low-spec target means the strip must be cheap to draw.

## 17. Vocal-overlap and clash warning from stems (partly_covered)

When both decks have a vocal at the same time, or one is about to enter inside the mix window, the waveform strip flags it and shows the outgoing track's next vocal-free stretch, using a vocal curve stored at prep time so the gig needs only a lookup.

- Place: v2 stage 6, as an extension of V2-084. The curve strip is already planned there. Add the live two-deck clash flag and the 'next vocal-free stretch' readout to V2-084's text (they only read the curve plus both decks' positions). If the user wants it earlier, a 1.2 version could come after HV-084's stem masks are stable, but nothing in 1.x depends on it and V2-084's own dependencies (V2-055) sit in stage 6.
- Size: S to M on top of V2-084 (the live clash flag and vocal-free readout are about S; V2-084 itself is M)
- Builds on: app/src/stems.rs:35-36 (STEMS order, vocals is index 3) and :329-337 (Mode::VocalModel, the fine-tuned vocal stem); app/src/stemjobs.rs (background, low-priority stem jobs that pause while a deck plays; the prep-time hook for the pass); app/src/stemmask.rs:43-73 and :191-205 (per-frame, per-band vocal mask with to_bytes/from_bytes, already stored beside the track; a vocal-energy curve can be read from it with no second separation); app/src/stemdeck.rs:99 (StemAudio::refresh_env, existing stem envelope code); app/src/livestems.rs:72-75 (rough live vocal estimate; not needed for a lookup design); reference/requirements/specs/crate-record.md:283 (`vocal_regions` analysis kind)
- Evidence:
  - reference/requirements/BACKLOG-v2.md:120 V2-084 'Vocal regions from the vocal stem' (chosen, M, depends on HV-084 and V2-055): a per-track pass that marks where the vocal stem is active, shown as a strip on the waveform, 'to avoid vocal clashes when choosing a mix point'. This is the per-track vocal-presence curve, stored beside the track. Not yet built.
  - reference/requirements/IDEAS-REGISTER.md:45 IR-015 and :529 (V2-084 row): the same idea, taken from rekordbox's vocal detection; :414 says passes never overwrite user edits (IR-010).
  - reference/requirements/ROADMAP.md:332: V2-084 is placed in v2 stage 6 'alongside the other analysis work' (stage 6 row at ROADMAP.md:307 also holds V2-055 and V2-105).
  - reference/requirements/specs/crate-record.md:283: the analysis record already reserves a kind named `vocal_regions`.
  - reference/requirements/BACKLOG.md:138 (HV-081) and :141 (HV-084): stems and library-wide stem preparation, offline, are built or in test. reference/parity/features.json:4097-4101 marks Traktor stems as implemented in Harvesta.
  - Not covered anywhere: the live two-deck overlap warning, the 'vocal about to enter inside the mix window' alert and the 'next vocal-free stretch of the outgoing track' readout. Grep of BACKLOG.md, BACKLOG-v2.md, BACKLOG-v3.md, IDEAS-REGISTER.md, ROADMAP.md, MODULES-v2.md and specs/feature-candidates-2026-11-16.md for 'vocal' and 'clash' found only the V2-084 and IR-015 lines (plus unrelated stem-mute rows). It is not in the feature-candidates list.
  - app/src: no vocal-activity analysis exists. Only stem separation and the stem deck exist (stems.rs, stemdeck.rs, stemmask.rs, stemjobs.rs, livestems.rs), so the curve itself is not built.

## 18. Intake queue for newly arrived music (partly_covered)

New files in a watched incoming folder are checked automatically (decode test, duplicate and near-duplicate match, tags, grid, key and loudness), sorted as ready, needs attention or already owned, and moved into the library with one confirm, never changing the originals.

- Place: v2 roadmap stage 4 (Crate first version), as an extension of Slice 3's inbox. Inbox and watcher are already planned there. The extras (integrity decode, tag completeness, near-duplicate verdict, grid/key suspect prompt, ready / needs attention / already owned) depend on V2-017 fuzzy identity, so add them as a second pass after the plain inbox, or fold them into V2-078 / V2-016. Not for Harvesta 1.1 or 1.2, which stay on the v1 app, where the plain drop-in is already built (HV-087).
- Size: M (the triage layer on top of the planned inbox is S to M; the inbox itself is already in Slice 3's M)
- Builds on: app/src/dropin.rs:153 (find_duplicate, copy-never-move rule), app/src/dropin.rs:29 (INBOX folder); app/src/track.rs:671-678, 869 (analyse, detect_key: grid, key analysis); app/src/browser_logic.rs:480-497 (import_folders, import_dropped); reference/requirements/specs/crate-record.md:158,202-205 (audio_hash and fuzzy fingerprint, for exact and near-duplicate match); reference/requirements/specs/crate-stage4-plan.md:54-62 (the inbox slice this extends)
- Evidence:
  - reference/requirements/specs/crate-stage4-plan.md:54-62 (Slice 3, Crate stage 4): live folder watcher and an inbox of new arrivals with accept/ignore rows; new files land in an inbox, never the library by themselves; V2-058 step 1 (inbox accepts the SoulseekQt download folder). This is the watched folder, the queue and the accept step.
  - reference/requirements/ROADMAP.md:305 (stage 4 names 'inbox for new arrivals'); MODULES-v2.md:100 (Crate does 'imports, inbox')
  - reference/requirements/specs/crate-record.md:158,191,202-205: BLAKE3 audio_hash exact identity, fuzzy fingerprint 'likely duplicates' (data exists, the finder V2-016 is parked). BACKLOG-v2.md:54 V2-016 (report-only duplicate finder, parked), V2-017 (fingerprint identity, chosen), V2-015 (missing-file manager, chosen)
  - BACKLOG-v2.md:114 V2-078 (set check: per track analysed, grid checked, loudness known; 'get it ready' runs missing passes), a gig-ready check that overlaps the triage verdicts
  - IDEAS-REGISTER.md:80 IR-040 (importers must survive bad files, skip and report); specs/crate-record.md:975-988 notes the likely-duplicate field is still to do
  - Not found in any plan: a per-file integrity decode check, a tag-completeness check, a grid/key suspect queue prompt, or a ready / needs attention / already owned verdict (grep for suspect, confidence, intake, integrity found nothing relevant)
  - Code (v1): app/src/dropin.rs:1-12,29,153-172 copies Explorer-dropped songs into Music/Harvesta Inbox and asks on a duplicate (same file or same name and length within 1 s); no folder watcher, no queue; app/src/track.rs:671-678 (analyse) and :869 (detect_key) analyse BPM/grid/key per loaded track; no 'suspect' or grid-confidence code in app/src

## 19. Panic and recovery chord (instant safe state) (new)

One keyboard or X1 chord that switches off all effects, drops pitch bend and loop roll, restores the last stable tempo and re-snaps the incoming deck by one beat without touching the playing deck, and a second press undoes it.

- Place: Harvesta 1.1 (gig-safety, after the 1.0 Traktor-parity backlog is done). Parity-first rule and 'v1 = whole backlog' decision say 1.0 is closed to non-parity adds. Needs a user decision on what 'last stable tempo' means (a snapshot taken when?), plus a test on the Yoga with the X1 and DB2.
- Size: S to M (S for keyboard chord with FX/bend/loop-roll reset and re-snap; M with the reversible snapshot and the 'last stable tempo' memory plus X1 chord mapping)
- Builds on: app/src/engine.rs:1366 (sync_deck) and engine.rs:1409 (align_phase) for the single-beat re-snap; app/src/transport.rs:895 and 908 (reset_controls, reset_mixer) as the list of fields to neutralise; do not reuse wholesale, since tempo and keylock must not change on the playing deck; app/src/fx.rs:2683 (lfo_reset_all) and per-unit fx flags (transport.rs fx array) for stopping FX; app/src/x1.rs and app/src/djmode.rs for chord mapping on the X1 (X1 mapping already holds a reset_to_traktor_default at x1.rs:3725); Snapshot-and-restore pattern needed for the second-press undo: not present, new code
- Evidence:
  - No panic/safe-state chord in any plan: greps of BACKLOG.md, BACKLOG-v2.md, BACKLOG-v3.md, IDEAS-REGISTER.md, ROADMAP.md and feature-candidates-2026-11-16.md find only unrelated 'panic' hits (HV-080 crash reporter BACKLOG.md:137, HV-052 crash-safe autosave BACKLOG.md:108, IR-040 importer panics IDEAS-REGISTER.md:80, ROADMAP.md:272 decision 35 screen-crash survival). None resets FX, bend, loop roll or tempo on one command.
  - Not in code: app/src grep for panic/all_fx_off/safe_state finds only crash handling (app/src/crash.rs:143, audio.rs:2423).
  - Nearest existing pieces are load-time resets only: Transport::reset_controls (app/src/transport.rs:895, zeroes tempo, bend, keylock, loop, reverse) and reset_mixer (transport.rs:908, clears FX flags, EQ, filter). These also reset tempo to 0 and keylock, so they would touch the playing deck and are not a safe base as-is.
  - Phase re-snap exists: Engine::sync_deck(i, phase) engine.rs:1366 and align_phase engine.rs:1409 (HV-099 test transport.rs:1654).
  - Master FX reset: fx.lfo_reset_all fx.rs:2683, reset_mixer_settings ui_master.rs:222 (Reset Settings, Traktor-parity menu item).
  - Traktor has no combined reset in features.json (only per-item resets), so this is not a parity feature; it is a user-value add. Related V2-106 only lists an 'emergency' track bucket (BACKLOG-v2.md:134), unrelated.

## 20. Extend and stretch moves: phrase-safe extend, loop-out and slip loop (partly_covered)

Slip loop, Extend N bars and Loop-out: loop moves that keep the track's timeline running underneath (using the existing Flux timeline), so exiting a loop lands on the right beat, with keyboard and X1 shortcuts.

- Place: Harvesta 1.1 (a post-1.0 addition), as an optional 'Slip loop' toggle plus an 'Extend N bars' command. It must not change the default Traktor-parity behaviour, which stays as it is. Since v1 is Traktor parity only and 1.0 is waiting for the HV-079 fix, nothing goes in before 1.0. If the user wants the larger idea (phrase-grid awareness, a loop-out ramp), put that in a v2 stage with the other perform features.
- Size: S to M. The slip loop and extend are small, because Flux already provides the virtual timeline. Extend means a loop of N bars with flux_pos engaged, then a release on the bar. Loop-out (halving each bar) is a small timed state machine. The bulk of the work is the keyboard, X1 layer and MIDI commands and the tests. M overall.
- Builds on: app/src/transport.rs:148-173 (flux_pos, flux_engage, flux_release); app/src/transport.rs:548-650 (start_auto_loop, loop_size_click, loop_off, toggle_loop, loop_size_step, set_loop_idx); app/src/transport.rs:686-714 (beat_jump, beat_jump_down, beat_jump_up); app/src/engine.rs:438 (phase); app/src/ui_controller.rs:693-702,1464 (loop and beat jump command routing; where new keyboard, X1 and MIDI commands would be added); app/src/transport.rs:1008,1047 (Flux and auto-loop tests, as a pattern for new tests)
- Evidence:
  - app/src/transport.rs:148-173,555-720 and BACKLOG.md HV-099: Flux is built, with a virtual playhead, flux_pos, flux_engage and flux_release. A loop, a held beat jump or REV engages Flux, and on release the deck resumes where the track would have been. This is the core of 'slip'.
  - reference/parity/features.json:1523-1547 (deck.transport.flux) and :3167 (flux.timeline): Flux button and green virtual playhead marked as parity features. Test: transport::flux_resumes_where_the_track_would_have_been (transport.rs:1008).
  - app/src/transport.rs:562 and test at :1047: an auto loop deliberately does NOT engage Flux (1.F13 parity). So a plain auto loop exit does not return to the timeline, which is the off-grid case in the proposal.
  - BACKLOG.md HV-067 (line 124): loops up to 64 beats, Loop Double/Halve, loop move and beat jump by loop size are done (rc.24). HV-067 only widens the sizes. It has no extend or loop-out behaviour.
  - app/src/transport.rs:686-714 beat_jump, beat_jump_down and beat_jump_up: whole-beat jumps, held and momentary in Flux. Tests at :1693 (hv099_beat_jumps_move_whole_beats...).
  - app/src/transport.rs:637 loop_size_step, ui_controller.rs:693-702,1464: keyboard and X1 route to loop size steps and beat jump.
  - grep for 'loop roll', 'extend' and 'loop out' in BACKLOG.md, BACKLOG-v2.md, IDEAS-REGISTER.md and specs/feature-candidates-2026-11-16.md found no planned feature. A 'Slip' hit at BACKLOG-v2.md:100 is unrelated (the word 'slip', not a feature).
  - BACKLOG.md:123: HV-031 auto phrase detection is rejected, so a phrase-aware grid is not planned. Bar-count phrases (a phrase means a bar count from bar 1) are used only in a drill (BACKLOG.md:189-192).

## 21. Recording review with A/B loop and slow-motion transition replay (partly_covered)

Open a recorded set or one transition on a timeline with beat grid and markers for where the levels crossed, the bass swapped and the beats drifted, and loop it at 25 to 100 percent speed without changing pitch.

- Place: Harvesta 1.x is too early: the markers and deck lanes need the session log (HV-133, 1.2) and the report measurements (HV-134), and replaying deck-aligned lanes needs more than the log supplies. Suggest a small 1.2 or later slice (load a recording on a deck with HV-126 markers, existing key-lock slow speed and loop, which mostly works already), and the full two-lane review with crossing, bass-swap and drift markers as an add-on to V2-104 in v2 stage 6 (Crate/mix report). The command-level replay variant stays in v3 with V2-065.
- Size: L for the full two-lane review; S to M for the cheap slice (slowed loop playback of a recording with track and transition markers)
- Builds on: app/src/stretch.rs:1 (Keylock/Stretcher, pitch-preserving slow playback); app/src/recorder.rs:103 (is_recording_file) and :83 (music_folders): recording files already identified; HV-126 tracklist and cue markers in recordings (BACKLOG.md:184); HV-133 session log (BACKLOG.md:191) as the source of deck/level/EQ/phase events for the markers; HV-134 / V2-104 mix report per-transition measurements (offset, loudness step) for the drift marker
- Evidence:
  - Mix recorder writes only a single stereo master WAV (app/src/recorder.rs:1-14, 164); no per-deck lanes are recorded, so a two-lane deck A / deck B view cannot come from the recording alone.
  - Key-lock stretch (tempo change without pitch change, Signalsmith) already exists: app/src/stretch.rs:1-12; a slowed 25-100 percent playback is feasible from it.
  - Recording files are recognised and kept out of the music collection: app/src/recorder.rs:83-103; HV-126 (BACKLOG.md:184) adds cue markers at each track start so a recording loaded on a deck has jump points.
  - HV-133 (BACKLOG.md:191) sampled read-only session log (deck states, positions, tempo, sync, faders, EQ) with 'no replay, no editing', 1.2; V2-103 full log (BACKLOG-v2.md:131), same limits.
  - HV-134 (BACKLOG.md:192) and V2-104 (BACKLOG-v2.md:132): mix report per transition with overlap length, beat offset, tempo gap, key relation, loudness step measured on the recording, but a report, not a replayable timeline.
  - HV-132 (BACKLOG.md:190) Retry transition and V2-108 (BACKLOG-v2.md:136) Transition rehearsal on a spare deck cover practising a blend, live, not reviewing a recording.
  - HV-131 beatmatch drill (BACKLOG.md:189) is the existing practice mode; V2-045 Practice mode (BACKLOG-v2.md:89) rejected; IDEAS-REGISTER.md:597 says Practice mode is covered by the internal mixer.
  - V2-065 performance capture / replay of commands is moved to v3 (BACKLOG-v3.md:46; ROADMAP.md:308-312), user: 'trellis works in v2. and eveything else is in v3'. Any replay of recorded deck commands belongs there.
  - V2-040 Flip (record and replay cue sequences) was rejected by the user (BACKLOG-v2.md:84).

## 22. X1 MK1 shift-layer map and LED language (partly_covered)

Extend the X1 MK1 SHIFT layer with loop roll, beat-jump size, tempo-range and key-match buttons, make the LEDs blink to show a key clash or a nearing mix-out, and show the layer map on screen when SHIFT is held.

- Place: Split. (a) Harvesta 1.1: the shift layer extras (loop roll sizes, beat-jump size, tempo-range cycle, key match) as new Jobs on the existing SHIFT/HOTCUE+SHIFT layers, plus the LED blink patterns for key clash and ready cue and the hold-shift overlay (x1.rs and ui_x1map.rs only, no engine change). (b) The mix-out LED and the set/clear mix points belong to v2 roadmap stage with V2-033 (mix points and countdown), since they need that data; wire the LED then. V2-050 is the home for the declarative layer system if it is built instead.
- Size: M (S for the LED patterns and overlay, S for the new jobs; mix-out LED waits on V2-033)
- Builds on: app/src/x1.rs:609-660 (Layer enum and fallback); app/src/x1.rs:725 (Job list; add LoopRoll, KeyMatch, SetMixIn/Out, TempoRange jobs); app/src/x1.rs:895-934 (default SHIFT table to extend); app/src/x1.rs:1605 led_frame and job_lit (extend lit/off to a pattern: off, steady, slow, fast, driven by a clock); app/src/x1.rs:1198-1227 (shift hold state, to time the one-second overlay); app/src/ui_x1map.rs (layer grid drawing, reuse for the overlay)
- Evidence:
  - app/src/x1.rs:609-660: four layers (Normal, SHIFT, HOTCUE, HOTCUE+SHIFT) exist and are kept per unit; Traktor-default SHIFT job table at x1.rs:895-934 (tempo, bend, jump start, next cue, key lock, tap).
  - app/src/x1.rs:1185-1227: SHIFT as Hold or Toggle layer key; Job list at x1.rs:725 already includes BeatJumpBack/Fwd, LoopIn/Out, KeyLock, Tap; encoder jobs LoopSize/LoopMove at x1.rs:1313.
  - app/src/x1.rs:1605-1620 led_frame and job_lit (x1.rs:~1590-1600): LEDs are driven from engine state, but only on/off by job (Cup flashes with the beat); no slow/fast blink patterns, no phrase, mix-out or key-clash states.
  - app/src/ui_x1map.rs (446 lines) and BACKLOG.md HV-048: mapping editor shows every control's job on each layer, lit live; this is a layer-map view, but not a hold-shift overlay.
  - BACKLOG.md HV-008 (built, X1s work as in Traktor); BACKLOG-v2.md V2-050 (parked): declarative X1 mapping with layers, LEDs driven from engine state (IR-042 to IR-045).
  - BACKLOG-v2.md V2-033 (chosen): mix-in/mix-out markers with a 'bars until mix-out' countdown, which the LED trigger needs; V2-030/V2-032 phrase labels and auto cues; V2-031 automatic phrase detection is rejected.
  - MODULES-v2.md:716: scripting plan includes event scripts on beat, bar, phrase and Mixxx-style controller mappings with layers (V2-087).
  - No row found for loop roll sizes, tempo-range cycle, key-match or key-clash LED, or the shift-held overlay.

## 23. Look-ahead decode and disk check of the next tracks (partly_covered)

Harvesta quietly reads ahead the next playlist tracks and loaded decks, and the whole playlist at set start. It marks any file that is truncated, throws decode errors or reads slowly, so you can swap the track before the mix.

- Place: Harvesta 1.2 for the one-pass 'whole playlist reads clean' check, as a new line in the HV-049 pre-gig check and the V2-078 set check, started by hand before a set and never while a deck plays. The continuous look-ahead during play goes after it (v2 Stage 1 or 2 with the V2-078 'get it ready' background runner), because background decode competes with the audio thread on the Yoga lowest-spec target and needs the HV-013 soak to prove no dropout.
- Size: M (S for a one-pass scan reusing decode_file with a clean/skipped-packet/duration-shortfall/read-time result; the live look-ahead with throttling and soak proof adds the rest)
- Builds on: app/src/track.rs:478 (decode_file_on, with a count of skipped DecodeError packets surfaced instead of ignored at :586 and :648); app/src/browser_logic.rs:319-345 and :460-469 (background JobMsg::Missing job and the '!' mark in the list; add a second mark for 'damaged' or 'slow'); app/src/pregig.rs:51-90 (Item/Level pass-fix-note and log_text, to add a 'music files read clean' check to the pre-gig button, HV-049); reference/requirements/BACKLOG-v2.md:114 (V2-078 per-track Set check page, the natural home for a 'decodes clean' column)
- Evidence:
  - reference/requirements/BACKLOG-v2.md:114 (V2-078 Set check: per-track file present, analysed, grid, cues, stems ready; runs passes in background never while a deck plays). It does NOT test that the audio decodes or reads fast; B8 in specs/feature-candidates-2026-11-16.md:30 only adds running time, duplicates, never-played.
  - reference/requirements/BACKLOG.md:105 (HV-049 pre-gig check, built; app/src/pregig.rs:1-8): checks devices, power, disk space and that the set's tracks are analysed; read-only. No decode or read-speed test of the music files.
  - app/src/browser_logic.rs:345 and :319 (e.missing = !p.exists()): background missing-file check only, with the '!' mark in the list. No truncation, decode-error or slow-read detection.
  - app/src/pregig.rs:573-578: analysis-cache validity (path, size, mtime, version, written to its end) checks Harvesta's own cache file, not the music file.
  - app/src/track.rs:478-560 (decode_file / decode_file_on) returns Err('could not decode any audio') and tolerates DecodeError packets (track.rs:586, :648) silently, so a damaged mid-file packet is skipped without being reported; this is the exact gap the feature would close.
  - reference/requirements/BACKLOG.md:75 (HV-021): load-time measured (275 ms, first load ~1 s) but only measures speed, no look-ahead on following playlist tracks.
  - IDEAS-REGISTER.md:80 (IR-040) is only about importers surviving bad library files, not music-file integrity. crate-stage4-plan.md:104 is Serato tag corruption. Nothing in BACKLOG, BACKLOG-v2, v3, ROADMAP or parity/features.json covers decode or CRC verify of music files, or a look-ahead scan during play.
  - Constraints that apply: HV-013/HV-086 (Yoga lowest-spec, callback budget) means background decode must be low priority and off the audio CPUs; no-music-file-changes rule is satisfied (read only).

## 24. Skill drills for hand-mixing (EQ swap, long blend, phrasing, key-change blend) (partly_covered)

Guided practice drills on your own rig that ask for one mixing skill at a time (EQ swap on the phrase, long blend, held bar count, fifth-apart key blend) and score timing, bar count and bass clash from deck and recorded mixer audio, with progress kept per drill over weeks.

- Place: Not before Harvesta 1.2, and best as a follow-on to HV-131/HV-133/HV-134 rather than a separate feature. Fold phrase-start and bar-count drills into the HV-131 drill framework in 1.2; the EQ-swap and low-end-clash scoring (needs per-channel DB2 capture and a low-band loudness measure) and the key-change blend drill go to v2 (Crate stage 6, with the full mix report V2-103/104), once phrase labels (V2-030) exist. Reason: 1.2 already owns the drill screen, score history, and session log this needs, and 1.0/1.1 are closed to new work.
- Size: L (M for bar-count and phrase-start drills added to HV-131; the rest is L because it needs per-channel capture, a low-end clash detector and a per-drill score store)
- Builds on: app/src/engine.rs:438 Deck::phase and engine.rs:2328 / rt.rs:1012 phase_gap (deck-to-deck beat offset, the base HV-131 scoring uses); app/src/grid.rs:414 beats_text and app.rs:1808 bars_per_phrase (bar/phrase counting); app/src/recorder.rs:322-355 capture peak path (starting point for per-channel level capture from the DB2); HV-133 sampled session log (planned) for deck states and bar counts
- Evidence:
  - reference/requirements/BACKLOG.md:189 HV-131 Beatmatch drill (A6), size M, 1.2: already includes a second drill that scores starting the incoming track on a phrase boundary, a drill screen, score history, and off in Gig mode
  - reference/requirements/BACKLOG.md:190 HV-132 Retry transition (A7) and BACKLOG.md:191-192 HV-133 session log / HV-134 first mix report: cover transition replay and per-transition metrics (overlap length, beat offset, loudness step)
  - reference/requirements/specs/feature-candidates-2026-11-16.md:16 (A6), :17 (A7), B2 mix report (per-transition overlap, key relation, phrase start, loudness step, trends across sessions)
  - reference/requirements/BACKLOG-v2.md:89 V2-045 Practice mode: rejected; IDEAS-REGISTER.md:597 says practice mode is covered by the internal mixer
  - reference/requirements/BACKLOG-v2.md:66-67 V2-030/V2-031 phrase labels (manual / automatic): phrase-grid scoring depends on these; no phrase labels exist in code beyond a bars_per_phrase display setting (app/src/app.rs:1808, app/src/grid.rs:414)
  - No match for EQ-swap, long-blend, bar-count or low-end-clash drills in any backlog, ideas register, roadmap or parity file; the only features.json practice hit is a Practice aid gig_reason (reference/parity/features.json:863)
  - Feasibility: external-mixer EQ/fader moves are invisible to Harvesta; scoring rests on deck audio level and recorded DB2 channel audio. Recorder code only has a master-style capture peak (app/src/recorder.rs:322-355), no per-channel loudness or low-band analysis

## 25. Tempo stability and drift measure (no-sync mixing) (partly_covered)

During a no-sync blend, show the live beat offset between the two decks in milliseconds, then summarise time in lock, worst drift and pitch-fader corrections, and keep the results as a trend across sessions.

- Place: Harvesta 1.2, as an extension of HV-131 (live strip plus post-blend summary during the drill and in real no-sync blends) with the sampling taken from HV-133 and the per-transition summary and trend fed into HV-134 / V2-104. Reason: the offset measurement and storage are already planned there; building it separately would duplicate them. The pitch-fader correction count and early/late analysis is the genuinely new part (needs tempo-fader change events logged in HV-133); the full cross-session trend belongs with V2-104 (stage 6, Crate).
- Size: S to M on top of HV-131/HV-133/HV-134 (about S for the live strip and summary, plus S for correction counting and early/late); M if built standalone
- Builds on: app/src/engine.rs:438 Deck::phase (beat phase of what is heard, latency-corrected); app/src/engine.rs:2328 phase_gap(e,a,b) (deck-against-deck phase difference, the right basis for the offset); app/src/engine.rs:996-1000 PHASE_LOCK_SECS and PHASE_LOCK_MAX (lock threshold ideas); app/src/ui_deck.rs:684 phase meter drawing (place for the live strip); HV-133 session log sampler (to be built in 1.2) for the per-blend sampling and cross-session storage; HV-134 mix report for the post-blend summary
- Evidence:
  - reference/requirements/BACKLOG.md:189 HV-131 Beatmatch drill (1.2): Check shows tempo error and beat offset with score history, uses Deck::phase, Sync off. Covers a one-shot check on a practice screen, not a continuous strip or per-blend summary.
  - reference/requirements/BACKLOG.md:191 HV-133 sampled read-only session log (1.2) includes sync and phase fields; BACKLOG.md:192 HV-134 first mix report: beat offset at each transition, saved with the recording.
  - reference/requirements/BACKLOG-v2.md:132 V2-104 full mix report: grid offset per transition (zero when SYNC on), trends across sessions; V2-103 full session log (BACKLOG-v2.md:131).
  - specs/feature-candidates-2026-11-16.md:16,23,24 (A6, B1, B2): offset in ms and trends already chosen by the user 16 Nov (ROADMAP.md:210).
  - reference/requirements/BACKLOG-v2.md:89 V2-045 Practice mode rejected (different thing: mouse/keyboard testing aid).
  - Not found anywhere: live drift strip in ms, threshold-crossing count, time in lock, worst drift, pitch-fader correction count, early/late classification. No code for it: grep of app/src finds only grid_verify.rs drift (grid-vs-audio, not deck-vs-deck) and engine phase code.
  - Phase meter exists as a display only: app/src/ui_deck.rs:684 (prefs.show_phase), parity row deck.sync.phase_meter in reference/parity/features.json:1411.

## 26. Cue-bus phase monitor for headphones (DB2 cue-assist) (partly_covered)

Make the existing per-deck Beat Tick usable as a headphone-only click pair for beatmatching: a different pitch or pan per deck, a cue-only route when mixing on the Xone:DB2, and a live ahead/behind readout in milliseconds.

- Place: Harvesta 1.2 (1.1 is possible if kept to the small parts). Everything it needs already exists, and nothing in it is a Traktor parity item, so it comes after 1.0 and fits next to A6 Beatmatch drill (HV-131), which reads the same phase offset. Not a v2 stage: no new architecture is needed.
- Size: S to M. A distinct pitch or pan for each deck's tick, a cue-only route for external mode, and an ms readout from Deck::phase() on top of the existing Beat Tick. Limit to the incoming deck and a one-deck-pair readout to keep it S. The risk is whether the DB2 can feed a cue-only signal back from Harvesta: in external mode the tick goes onto the deck's own channel, and the DB2's cue button decides what is heard. A true cue-only path needs a separate output pair or the Harvesta headphone device.
- Builds on: app/src/engine.rs:827 (tick_sample, tick generation); app/src/engine.rs:1809-1822 (tick routing: cue vs external channel); app/src/engine.rs:436-440 (Deck::phase(), latency-compensated); app/src/engine.rs:1599-1600 (next beat line ahead of the playhead); app/src/ui_deck.rs:684-700 (phase meter row, master_phase at 616); app/src/ui_deck.rs:1465 (Beat Tick button)
- Evidence:
  - app/src/engine.rs:107-110 and 827: Beat Tick is a 1.5 kHz, 25 ms blip fired on each grid beat of a deck (manual 1436-1438), played per deck.
  - app/src/engine.rs:1809-1822: in internal mixer mode the tick goes only to the cue (headphone) bus; in external mode (Xone:DB2) it goes onto the deck's own channel, so the DB2's cue button decides where it is heard. It is not guaranteed to stay out of the master.
  - app/src/ui_deck.rs:1465-1466 and engine.rs:202: per-deck 'Beat Tick' button; it is mappable (BACKLOG.md line 76, HV-020; keyboard.rs:1417).
  - app/src/ui_master.rs:638: a separate Master Clock TICK metronome exists.
  - app/src/ui_deck.rs:616-691 and engine.rs:436-440: the visual phase meter and Deck::phase() exist, but there is no ms readout. Traktor's phase meter is visual only (features.json:1411, deck.sync.phase_meter).
  - Gap: no per-deck pitch or pan, so the two ticks sound alike. No cue-only tick in external mode. No ahead/behind ms indicator.
  - reference/requirements/specs/feature-candidates-2026-11-16.md A6 and BACKLOG.md HV-131: Beatmatch drill (1.2) shows beat offset after 'Check', but is a practice mode and not a live cue aid. Neighbouring, not the same.
  - No row in BACKLOG, BACKLOG-v2, BACKLOG-v3, IDEAS-REGISTER or ROADMAP for a cue click pair or an ms phase readout (grep found none).

## 27. Small-screen and low-light display profiles with a keyboard cheat-sheet overlay (partly_covered)

An opt-in set of display profiles (larger type, high contrast, single-deck focus for small laptop screens) that switch with one key and are remembered per laptop, plus a held-key overlay that prints the current keyboard map and X1 layer map on screen.

- Place: Harvesta 1.1, built as two separate pieces. (1) The cheat-sheet overlay: read-only, no parity conflict, and fed by the keyboard map and HV-048's X1 layer data. (2) Display profiles: a global egui zoom and a high-contrast colour set riding on the HV-111 skins work, plus a deck-focus toggle. The reflow part conflicts with the HV-064 and HV-078 rule of Traktor parity with no additions of our own. The user would need to approve it as an opt-in, off by default, so the default screen stays identical to Traktor.
- Size: M (overlay S; zoom and contrast profile S-M; single-deck focus and fewer-rows reflow M-L)
- Builds on: app/src/ui_settings.rs:63 (scale(), the layout scale atomic, and ui_settings.rs:1775 the font size combo); app/src/keyboard.rs:894 (keyboard mapping struct) and keyboard.rs:383 (Ctl list with names) as the data source for the overlay; app/src/ui_controller.rs (X1 layer data and the HV-048 editor picture) for the layer-map half; app/src/ui_prefs2.rs (Preferences pages); app/src/wave.rs:328 and app/src/wave.rs:512 (pixels_per_point-aware drawing, so egui zoom stays sharp); HV-111 skin loader (skin.rs, new file, 1.1 branch) for contrast colour sets
- Evidence:
  - No display profile, UI zoom, high-contrast or single-deck focus exists in app/src. Greps for high-contrast, ui-scale, font-scale, cheat-sheet and small-screen found only unrelated pixels_per_point uses (wave.rs:328, wave.rs:512, ui_browser.rs:880).
  - No held-key keyboard-map overlay exists. keyboard.rs:1-5 holds the Generic Keyboard mapping logic and the Traktor Controller Manager table, with no on-screen printout.
  - Browser font size is built: ui_settings.rs:1775-1778 (font size combo) and HV-057 in BACKLOG.md:113 (font face, built). Parity row prefs.browser.font in reference/parity/features.json:13399 says size only, face fixed.
  - Deck and mixer sizing options exist as Traktor parity: HV-015 Decks Layout (BACKLOG.md:71), HV-016 Mixer (BACKLOG.md:72), HV-029 no-mixer layout for the Xone:DB2 (BACKLOG.md:85). HV-064 (BACKLOG.md:120) makes the main screen pixel-match Traktor and HV-078 (BACKLOG.md:135) rules out additions of our own in Preferences, so profiles that reflow the screen are an addition that conflicts with those.
  - HV-048 (BACKLOG.md:104) is the controller mapping editor. It already shows a picture of the X1 with each control's job per layer (normal, SHIFT, HOTCUE), lit live. This covers the X1 layer-map half, but in an editor, not a held-key overlay.
  - IR-012 (IDEAS-REGISTER.md:42) is a lean gig browser with fewer panes and bigger rows. It is only an idea and is tied to V2-074 (Crate), not to the deck screen.
  - HV-111 (BACKLOG.md:169) is skins as data files for v1.1, first used by the Vinyl skins (HV-108). It is the natural home for colour and contrast variants.
  - IR-051 (IDEAS-REGISTER.md:91): one theme file (colours, row heights, fonts), no user-built layout language.
  - No backlog or ROADMAP row mentions a small-screen or low-light profile, a cheat-sheet overlay, or the 1366/1280 minimum-spec screen size.

## 28. Practise ladder: progressive curriculum with saved goals (partly_covered)

A practise ladder takes the beatmatch drill through steps of rising difficulty (matched BPM, wider BPM gaps, then key and blend exercises). Each step has a pass mark and a tip, the next step unlocks after three passes in a row, and goals and streaks are saved in a local file.

- Place: Harvesta 1.2, as an add-on to HV-131, not before it. The ladder is a curriculum and progress layer over the drill runner, which is itself 1.2, unbuilt and still needing design. Only the first rungs fit a drill that scores tempo error and beat offset (matched BPM, +4 and +8 BPM gap). Key neighbour, key clash, half-time swap and 32 or 64 bar blends need blend scoring that does not exist in the plan. Treat those as a later step, after HV-133 and HV-134 or in v2. It must also be off while DJ power mode is on, like HV-131.
- Size: S for the first rungs (curriculum data, three-in-a-row unlock, JSON progress file, progress page) once HV-131 exists; M to L if the blend rungs need new scoring
- Builds on: Not yet buildable: the drill runner (HV-131) does not exist in app/src. Once built, it builds on Deck::phase / phase_gap scoring in app/src/engine.rs and on the existing local-file pattern in app/src/datafolder.rs and app/src/safe_write.rs for saved progress. The proposed progress file would sit beside the HV-131 score history. Exact line numbers not checked.
- Evidence:
  - reference/requirements/BACKLOG.md:189 (HV-131 Beatmatch drill, 1.2, status new, not built): drill runner is only planned; Check with tempo error and beat offset plus score history; design first; no ladder or progression
  - reference/requirements/specs/feature-candidates-2026-11-16.md:16 (A6 Beatmatch drill, M, 1.2, needs design; chosen by the user 16 Nov, decision line 5)
  - reference/requirements/specs/feature-candidates-2026-11-16.md:17 (A7 Retry transition, needs session log HV-133) and BACKLOG.md:191-192 (HV-133 session log, HV-134 mix report)
  - reference/research/v2/practice-prep-performance-prior-art.md:20-21 (rows 11 and 12: Melodics gamified practice and Beatmatch PRO scored beatmatch already recorded as prior art)
  - reference/requirements/BACKLOG-v2.md:89 and IDEAS-REGISTER.md:597 (V2-045 Practice mode rejected: covered by the internal mixer)
  - app/src: no drill, curriculum or progress code. Only 'drill' hits are comments about the cable-pull test (audio.rs:2161, 4000; db2.rs:5, 17, 179)
  - No ladder, curriculum, streak or saved-goals row in BACKLOG, BACKLOG-v2, BACKLOG-v3, IDEAS-REGISTER or ROADMAP (grep for ladder/streak/curriculum/gamif returned only unrelated Ladder filter and Melodics research rows)

## 29. Trim assist: loudness delta for the DB2 channel trim (partly_covered)

On load, Harvesta shows beside each DB2 channel how many dB louder or quieter the new track is than the other deck's track (for example 'trim down 2 dB'), from a stored loudness measure, so you can set the hardware trim before the transition, with no change to the audio.

- Place: Harvesta 1.2 (after the 1.1 recording tracklist). The first version needs no new analysis: the delta of the two decks' existing auto_gain_db values is already a loudness-difference hint on the Traktor scale. Real LUFS and true peak share one new loudness measure with V2-104 (1.2 first version), so build them together. If LUFS stays out, ship the delta as 1.1 and add LUFS later with V2-104.
- Size: S for the delta from existing auto_gain_db (a UI hint plus a preference); M if LUFS and true peak are added (new analysis pass, library column, collection field), shared with V2-104
- Builds on: app/src/library.rs:787-793 and 893 (traktor_loudness, auto_gain_db), 938 (analysis result carries gain_db); app/src/engine.rs:227 and mixer.rs:458 (per-deck auto_gain_db set on load, a hook for the on-load comparison); app/src/library.rs:85 and 1246 (gain_db stored in the collection and shown in the browser); app/src/ui_deck.rs (deck header, place for the arrow and dB text)
- Evidence:
  - app/src/library.rs:787-793 auto_gain_db, 840 gain_for_loudness, 893 traktor_loudness: per-track loudness analysis and gain already exist (Traktor-parity weighting, tested to ~0.3 dB against Traktor 4.4.1), stored as LibEntry.gain_db (library.rs:85) and shown in the browser Gain column (library.rs:1246)
  - app/src/engine.rs:227 Deck.auto_gain_db set at load via mixer.rs:458 on_load; engine.rs:1632-1634 applies it to deck output in External mode (features.json prefs.mixer.external.autogain, gain.autogain). So the per-track number exists, but it alters the audio, which the proposal explicitly avoids
  - BACKLOG.md:132 HV-075 and BACKLOG.md:163 HV-105: HV-075 covers recorder gain, not the trim; HV-105 is true-peak in limiters only, not an analysis readout
  - BACKLOG-v2.md:132 V2-104 (mix report) says only traktor_loudness exists, no LUFS or K-weighting, and a loudness measure is part of that work; V2-078 (BACKLOG-v2.md:114) lists 'loudness known' per track; IDEAS-REGISTER.md:103 IR-063 names libebur128 as the loudness code candidate
  - Not found anywhere: LUFS / true-peak per track, a cross-deck loudness delta on load, a 'trim up/down N dB' hint beside the DB2 channel. Grep over BACKLOG, BACKLOG-v2/v3, IDEAS-REGISTER, ROADMAP, MODULES-v2, specs and app/src found no such row

## 30. Mix against a reference (compare with a pro transition) (partly_covered)

Load any local mix as a reference, pull out its transitions as loudness, bass and overlap-length curves, and lay your own recorded transitions over them with notes such as 'overlap was 8 bars shorter' and 'bass overlapped for 12 bars'.

- Place: Stage 6 (Crate Recordings shelf), as an add-on to V2-104. The mix report is chosen there; a reference comparison needs its measured loudness and recording analysis, plus the 'recording half is research' work. Not 1.1 or 1.2: HV-134 is deliberately grid-based and has no recording analysis.
- Size: L to XL (research). Transition extraction from a finished continuous mix needs track-boundary and overlap detection without a tracklist, which is hard and has no off-the-shelf approach. Per-bar loudness and low-band curves are the easy part (M). The overlay UI and the notes are S to M.
- Builds on: reference/requirements/BACKLOG-v2.md:132 (V2-104) as the host feature: reuse its per-transition record and its loudness measure; reference/requirements/BACKLOG.md:191 (HV-133 session log) for deck state, tempo and overlap data; app/src/library.rs:788 (traktor_loudness) as the starting point for loudness; a short-time windowed measure still has to be added; app/src/recorder.rs:164 (recorder::start) for the user's own recordings as the comparison input; app/src/autogrid.rs and app/src/stems.rs for beat grids and band or stem separation, if the low-band curve uses them (the stems module may be reusable for bass)
- Evidence:
  - reference/requirements/BACKLOG-v2.md:132 (V2-104 Mix report full): per-transition overlap length, loudness step measured on the recording, trends across sessions. It covers analysing the user's OWN mixes, but nothing loads a reference mix or compares against it. Also notes that no LUFS or K-weighting exists today.
  - reference/requirements/BACKLOG.md:192 (HV-134 first mix report, 1.2) and BACKLOG.md:191 (HV-133 sampled session log): the user's own transition lengths, taken from the session log.
  - reference/requirements/BACKLOG-v2.md:131-136 (V2-103 to V2-108) and specs/feature-candidates-2026-11-16.md lines 24-29 (B2, B5, B7): own-mix reports, transition marks, rehearsal deck. None has a reference-mix import or a pro-curve overlay.
  - reference/requirements/BACKLOG-v2.md:89 (V2-045 Practice mode, rejected) and BACKLOG.md:189 (HV-131 beatmatch drill): the only existing practice features, and neither compares against a reference.
  - grep of BACKLOG*.md, IDEAS-REGISTER.md, ROADMAP.md and the feature-candidates spec for 'reference mix', 'pro transition' and 'compare transition' found no matching row.
  - app/src/library.rs:788,810 traktor_loudness (whole-track gain only, no per-bar curves); app/src/recorder.rs:37,164 recorder writes files (RecInfo, start); app/src/wave.rs:655 level_brightness is a display helper. No band-energy-over-bars or transition-extraction code exists.

## 31. Low-end clash and phase warning from the DB2 recording (new)

After a mix, Harvesta marks the bars where two tracks both carried heavy bass or cancelled each other in the low end, names the tracks, and says which bass cut was probably missing.

- Place: A v2 roadmap stage, as an add-on to V2-104 in the Crate Recordings shelf (stage 6), not 1.1 or 1.2. Reason: the recording is the DB2's finished mix, so the two decks cannot be told apart from it. Harvesta has no EQ or fader state because DB2 MIDI is declined. The feature needs the same research V2-104 already lists: fitting the known deck signals to the recorded return. An offline version that uses Harvesta's own per-deck signals (before the DB2) could be tried in stage 6 once V2-103 exists. Live monitoring of the DB2 returns is a poor fit, because nothing is available to compare against.
- Size: M to L (M for a low-band overlap check from the per-deck signals plus the session log; L once audibility and the missing EQ move have to be worked out from the recording)
- Builds on: app/src/recorder.rs:1-14 and recorder.rs:164 (start) and recorder.rs:255 (feed): the mix recorder, including the External source that records the DB2 mix returned over USB (HV-031).; app/src/recorder.rs:338 (capture_block): the ring that carries the DB2 return.; app/src/stemmask.rs:23 (band_edges): existing band splitting.; app/src/livestems.rs and app/src/stemdeck.rs: per-deck stem signals.; app/src/wave.rs: per-band energy, the basis of the HV-040 waveform colours.; V2-103 session log and V2-104 mix report (planned): per-transition structure to attach the clash marks to.
- Evidence:
  - No code: grep for clash, masking, phase correlation and bass overlap in app/src finds only controller-mapping clashes (rig.rs:661, rig.rs:799) and a Windows symbol note (audio.rs:4400). Nothing analyses low-band overlap or cancellation.
  - BACKLOG-v2.md:132 (V2-104 Mix report): per-transition overlap length, grid offset, tempo gap, key relation, phrase start and loudness step. No low-band clash or phase item. Its audibility problem (which deck is heard) is marked research. The user ruled out DB2 MIDI: 'DB2 midi.. no.'
  - BACKLOG-v2.md:120 and IDEAS-REGISTER.md:45 (V2-084 / IR-015): vocal regions from the vocal stem, used to avoid vocal clashes. Same idea for vocals, not bass.
  - BACKLOG-v2.md:131 (V2-103 Session log) and specs/feature-candidates-2026-11-16.md:23-24 (B1, B2): the log and report this feature would attach to.
  - specs/feature-candidates-2026-11-16.md:11 (A1, recording tracklist and cue markers, 1.1): supplies the timeline marks and track names.
  - HV-084 (BACKLOG.md:141) and V2-055 stem passes exist for stems and band analysis. HV-040 (BACKLOG.md:96) is the bass-to-treble waveform colouring.
  - reference/parity/features.json and ROADMAP.md: no matching entry or parked item (grep for clash, masking, phase, low end, muddy gave nothing relevant).

## 32. Vocal lane and vocal-clash warning (partly_covered)

Show where the vocals are on each deck's waveform and overview, and warn on the deck headers, with a bar countdown, when two vocals are about to overlap.

- Place: V2 roadmap stage 6, merged into V2-084 (already planned there). Add the clash warning and countdown as an extension of V2-084, or as a new row V2-084b that depends on it. It needs stems, which are only fully available once V2-055 and HV-084 give each track a vocal-activity pass. It could ship earlier in Harvesta 1.2 if V2-084 is pulled forward, but 1.x is closing and parity-first, so stage 6 is the safer default. The 'light detector' option is not recommended, because the stem route is already decided and costs no new model.
- Size: S to M extra on top of V2-084. The lane is already sized M. The clash logic is small: compare two decks' per-bar vocal flags against the beat grid and show a header badge. Roughly S, plus UI polish.
- Builds on: app/src/stemdeck.rs:214 StemSet (four parts, vocals is index 3), the source for per-bar vocal activity; app/src/stemmask.rs:45 Masks (per-band masks computed from the four stems) and stemmask.rs:73 Masks::make, a hook for a cheap vocal-energy envelope; app/src/stemjobs.rs (background stem job queue; it pauses while a deck plays), where a vocal-regions pass can run after separation; app/src/wave.rs:202 draw_waveform_with (it already takes StemRows) and wave.rs:492 draw_overview, where the lane strip is drawn; app/src/ui_deck.rs (deck header, where the warning and countdown go); app/src/livestems.rs (instant split, so playing tracks that have no finished stems still give a rough vocal signal)
- Evidence:
  - reference/requirements/BACKLOG-v2.md:120 V2-084 'Vocal regions from the vocal stem': an enrichment pass that marks where the vocal stem is active, shown as a strip on the waveform, to avoid vocal clashes when choosing a mix point. Status chosen (user 2026-11-13), size M, depends on HV-084 and V2-055. This is the vocal lane half of the proposal.
  - reference/requirements/IDEAS-REGISTER.md:45 (IR-015) and :529 (V2-084 candidate row): same idea, rekordbox vocal detection as prior art, regions read off the vocal stem with no new model.
  - reference/requirements/ROADMAP.md:333 places V2-084 in stage 6, 'an enrichment pass, alongside the other analysis work'.
  - reference/requirements/BACKLOG-v2.md:74 V2-055 enrichment layer, with 'a pass for vocal regions can be read from the vocal stem'. specs/crate-record.md:283 already lists `vocal_regions` as a record kind.
  - NOT covered: the two-deck clash warning on the deck headers with a bar countdown. grep for 'clash' and 'vocal' across BACKLOG.md, BACKLOG-v2.md, BACKLOG-v3.md, MODULES-v2.md and specs/feature-candidates-2026-11-16.md found nothing. V2-084's text mentions only a strip on the waveform, with no overview strip and no alert.
  - NOT covered: the 'light detector on the Yoga' option. V2-084 deliberately uses the stem model (HV-081 / HV-084, accepted) and says 'no extra model'.
  - reference/parity/features.json:4097-4101: Traktor has stems only. It has no vocal lane or clash alert, so this goes beyond Traktor parity and belongs in v2, not v1.
  - BACKLOG-v2.md:66-68: automatic phrase detection (V2-031) is rejected. The 'vocal starts within N bars' countdown needs only the beat grid, not phrase detection.

## 33. Timing audit of cue and loop landing (drop-on-the-one) (new)

A practise report that logs every cue press, loop engage and deck start against the nearest beat or bar line and shows mean offset, spread and a histogram, so you can see if you land early or late and which control does it.

- Place: v2, alongside gig history (V2-022) and the practise/analytics side. Not 1.1/1.2: it is not Traktor parity, and 1.x closes when v2 starts. First prove per-press X1 HID timestamps on the Yoga; without them it can only show landing vs. grid, not controller vs. human split.
- Size: S for landing-vs-grid offsets and histogram from logged presses; M if separating controller latency from human timing (needs verified device timestamps and a calibration step).
- Builds on: app/src/transport.rs:64 (quantized(): nearest grid position, the reference for 'offset from nearest beat'); app/src/rt.rs:1092 (audio-thread quantized jump, source of the true landing position); app/src/x1.rs:261 (HID batch with per-record u64 timestamp, if proven); app/src/recorder.rs and app/src/looprec.rs (existing recording and event paths where a press log could attach); app/src/witness.rs (precise-clock logging pattern)
- Evidence:
  - Plans: grep of BACKLOG.md, BACKLOG-v2.md, BACKLOG-v3.md, IDEAS-REGISTER.md, ROADMAP.md, MODULES-v2.md and specs/feature-candidates-2026-11-16.md for timing audit, landing, human timing, practise, Melodics found no row for a user-timing audit.
  - BACKLOG.md HV-099 (line 157): Snap and Quantize put cues, loops and jumps on the grid. That is the fix, not a measurement. The audit only means something with Quantize off or for the raw press time; with Quantize on, landings are exact by design.
  - IDEAS-REGISTER.md IR-176 (line 327) and specs/experiments-and-measurements.md:39,140: report mean, median, p99, max for hardware timing, but for engineering measurement (E3b click alignment), not for the DJ's own cue habits.
  - BACKLOG-v2.md V2-022 (gig history) and IR-024: history of sessions and played tracks, no per-press timing.
  - app/src/x1.rs:261-265: the only timestamp use is in the first-read batch parser (u64 per record), with the length reading unproven. The X1 MK1 is read as raw HID, not MIDI (x1.rs:1206 notes the MIDI mode is absent), so the 'X1s send MIDI timestamps' premise is wrong for this app. Per-press device timestamps are not proven usable.
  - app/src/transport.rs:64,102,1151: quantized() and the snap_and_quantize test; app/src/rt.rs:1092: the audio thread makes a quantized jump on its beat. These give the landing target but no log of press time vs. beat.

## 34. Dead-signal monitor per DB2 channel (partly_covered)

While a deck plays in External mode, Harvesta watches the samples it hands to each DB2 channel and, if they go silent or freeze for about 300 ms, shows a per-channel alarm, writes a timestamped log entry, and can start the existing stall recovery.

- Place: Harvesta 1.1. It is gig safety on the existing DB2 path and a small add to the supervisor, health log and soak criteria. It fits as a follow-on to HV-041 and HV-046 and does not need the v2 engine seams. Keep the post-driver return meter out of scope (not exposed by the device); only the delivered-samples check is buildable. Tie it to deck-playing state so a paused deck or a track gap does not alarm, and an EQ-killed or faded-down channel is a user choice, so the alarm should key on exact digital zero or repeated-buffer, not low level.
- Size: S (about 2 to 3 days: per-channel zero and repeat detector in the callback, 300 ms debounce, alarm banner per deck, timestamped health-log line, soak criterion, optional hook into the existing reset). Drop to XS if auto-recover and the return meter are left out.
- Builds on: app/src/audio.rs:1583-1587 and 2052-2064 (watchdog timing and the stall hook; reuse the same supervisor tick); app/src/audio.rs:2243-2247 and 2408 (existing reset path and stall counter, for the optional auto-recover); app/src/rt.rs:143, 154, 547-629 (callback publishing meters to the mirror; add a per-output-channel last-nonzero or changed-sample tracker with atomics only); app/src/engine.rs:286-307 (running RMS and peak helper); app/src/outputs.rs (OutputMap deck-to-DB2 channel routing: A 1/2, C 3/4, B 5/6, D 7/8); app/src/health.rs:62-85 and 423-437 (health log fields, stats counters) and soak.rs:337-354 (add 'no dead-signal events' as a pass criterion)
- Evidence:
  - The existing watchdog only detects a missing callback, not silent or frozen content. It fires when no callback has arrived for STALL_AFTER (400 ms) or 4 periods: app/src/audio.rs:1583-1587, 1610, 2052-2064. It then counts a stall at audio.rs:2408 (health.rs:83-85, `stalls`), and the soak checks stalls, gaps and late callbacks (soak.rs:316-354). A DB2 that keeps calling back while delivering zeros or a repeated buffer passes unnoticed.
  - Recovery path exists: the watchdog resets the DB2 under its rules (audio.rs:1483, 2243-2247). HV-023, HV-037, HV-038, HV-042 and HV-046 (Devices page 'Reset the DB2' with live health: dropouts, stalls, recoveries) cover callback-level stalls and recovery. HV-032, HV-036 and HV-041 are prevention only; HV-041's (c) wants zero dropouts and zero stalls, but no content check anywhere.
  - Per-deck and master level data already reach the UI: rt.rs:143 (`meter`), 154 (`master_meter`); engine.rs:248 (`pub meter`), 286-307 (running RMS and peak in dBFS). No per-DB2-channel post-routing check and no alarm or event log tied to it.
  - Part of the unmet part is not buildable: rt.rs:596-601 (panic caught, block filled with silence, counted) is the only 'silence' event, and it is not a signal monitor. A post-driver return meter is not feasible in Harvesta: the DB2 ASIO/USB path is output-only for audio we send, and no backlog or code entry exposes a return meter. No hits in BACKLOG.md, BACKLOG-v2.md, BACKLOG-v3.md, ROADMAP.md, IDEAS-REGISTER.md, MODULES-v2.md or specs/*.md for dead-signal, dead air or silence detection.
  - Neighbours, not the same: V2-053 (audio overload indicator, parked, xrun counter and UI watchdog, IR-048); IR-161 (define underrun behaviour, Combine Link, V3-004); HV-049 (pre-gig check, one-shot, nothing playing); HV-023 test text ('the logged silence matches what was heard') shows silence is currently judged by ear against the log.

## 35. Auto cue set: standard 8-slot cue layout per track (partly_covered)

One action in prep, and optionally at first load, fills the hot-cue pads of each track with a fixed, user-editable 8-slot layout (first beat, intro end, breakdown, drop, second breakdown, outro start, last beat, loop) in fixed colours, never overwriting existing cues, and saves the layout as a template.

- Place: Fold into V2-032 (rule-based auto cues) as its slot-template mode and build after V2-030 phrase labels and V2-033 mix points in Crate (v2 stage 4 or later). Reason: slots 2, 3, 4, 5 and 6 need phrase and breakdown analysis that does not exist yet. Only slots 1 (first beat), 7 (last beat) and 8 (a loop) could ship earlier as a small 1.2 'basic standard cues' step on top of the existing AutoGrid logic, but that is a thin slice and best left with V2-032.
- Size: M (L if it also has to detect breakdowns and drops itself instead of reading V2-030 labels)
- Builds on: app/src/transport.rs:332-336 (hotcue_index, first_free_hotcue: slot occupancy check, supports never-overwrite); app/src/transport.rs:350-365 (hotcue_down, add_cue: how a hotcue is stored on a slot); app/src/grid.rs:61-73 (CuePoint with kind, pos, len, name, hotcue slot; CueType::Cue/Loop); app/src/ui_deck.rs:1766-1776 (hotcue_fill: colour is by cue type today, not per slot, so fixed per-slot colours need a new field or mapping); app/src/browser_logic.rs:1036-1047 (Automatic Markers hook at load, the place for first-load fill); app/src/browser_logic.rs:1252 (analyze_entries, batch analysis path for the prep action); app/src/collection.rs:2904 (user_hotcues, stored cue handling)
- Evidence:
  - reference/requirements/BACKLOG-v2.md:68 (V2-032 Rule-based auto cues, parked, M, depends on V2-030): generate hot/memory cues from rules (first downbeat, every 32 bars, phrase starts), preview, no overwrite by default; the rekordbox study adds learn-from-a-cued-playlist and never-overwrite
  - reference/requirements/IDEAS-REGISTER.md:41 (IR-011): auto cues learn from a training playlist, Auto and Manual modes, never overwrite
  - reference/requirements/BACKLOG-v2.md:59 (V2-030 Phrase labels, manual, parked, L): Intro, Verse, Build, Drop, Breakdown, Outro as coloured sections; this is where intro end, breakdown, drop would come from
  - reference/requirements/BACKLOG-v2.md:66 (V2-033 Mix-in/mix-out points, chosen, M, Crate stage 4): intro start/end, outro start/end markers; IDEAS-REGISTER.md:389-391 (IR-041): analyser pre-fills intro start and outro end
  - reference/requirements/ROADMAP.md:353 lists V2-030 and V2-032 in the parked list; ROADMAP.md:306 puts V2-033 in stage 4 (Crate first version)
  - reference/requirements/BACKLOG-v2.md:122 (V2-086, chosen): copy cues between two tracks, a different feature but shares the cue-writing path
  - reference/requirements/BACKLOG-v2.md:111 (V2-021): snapshot before every batch job incl. auto-cue run, so a run is already assumed to be a batch job
  - reference/requirements/specs/crate-record.md:349 (export profiles have their own slot limits; do not assume 8) and :538 (auto-cue run is a 'batch' job)
  - app/src/browser_logic.rs:1036-1047: existing 'Automatic Markers' fills only slot 1 with an AutoGrid cue at the first grid beat on load when the track has no cues (Traktor parity); no layout or template exists
  - No code for phrase, intro/outro or breakdown/drop detection in app/src (grep for phrase/intro_end/outro finds only the Bars-per-Phrase beat counter); not in specs/feature-candidates-2026-11-16.md or BACKLOG-v3.md
  - Real prior art in the proposal is Mixed In Key; there is no mention of fixed per-slot colours or a saved template in any plan row

## 36. Library audio-quality audit (new)

A read-only audit of a playlist or the whole library that flags fake lossless, very low bitrate, upsampled files, clipping and true-peak overs, long trailing silence, mono-collapsed stereo and truncated or corrupt files, shown as sortable columns and a smart-playlist filter.

- Place: Harvesta 1.2, as an analysis column set plus a smart-playlist field. Fallback: the Crate prep app (V2-001, v2 Crate stage) if 1.x is closed to new library features. Reasons: it is read-only, so HV-050 stays satisfied. It reuses the existing Bitrate column, smart-playlist fields and loudness analysis pass. It is a once-per-file prep job that suits the Yoga CPU. It is not a Traktor parity feature, so it is not part of 1.0 or 1.1. Crate is the natural long-term home, because V2-001 already lists problem tools there.
- Size: M (S for bitrate, silence and mono checks and the columns; M for the spectral fake-lossless detector, which needs an FFT cut-off heuristic and tuning on real files; true-peak overs reuse HV-105)
- Builds on: app/src/library.rs:1389 (estimate_bitrate, bitrate field at :67 and the Bitrate column at :1028 and :1242); app/src/collection.rs:405, :438 and :683 (SField::Bitrate smart-playlist filter machinery; new audit fields would be added as more SField entries); app/src/library.rs:891 (loudness analysis block loop with a -70 dB silence gate; the same per-file decode pass can carry the new checks); app/src/collection.rs:1969 (Check Consistency report: a place to show or link the audit results); app/src/library.rs:1028-1319 (Col enum and sortable columns, for the new sortable audit columns); app/src/pregig.rs (pre-gig check, to optionally surface 'N files flagged' without duplicating its logic); app/src/track.rs (decoder, for truncated or corrupt detection and the sample rate versus content check); HV-105 true-peak code (commit 7fcfea3), reusable as the oversampled peak meter
- Evidence:
  - No plan row covers it. Searches of BACKLOG.md, BACKLOG-v2.md, IDEAS-REGISTER.md, ROADMAP.md and MODULES-v2.md for fake lossless, spectral cut-off, upsampled, mono-collapse, trailing silence and audio-quality found nothing relevant.
  - BACKLOG-v2.md:35 (V2-001, the Crate prep app): its problem tools are only 'missing, duplicates'. It has no quality analysis.
  - BACKLOG.md:105 (HV-049, pre-gig check) and BACKLOG.md:110 (HV-054, Check Consistency) are about files being present and analysed, not about audio content. app/src/collection.rs:1969 is Check Consistency and depends on the `missing` flag only.
  - BACKLOG.md:163 (HV-105, true-peak limiter, built): true peak is measured in the playback limiter only, never per file. BACKLOG.md:132 (HV-075): the clip indicator is on the recorder input meter only.
  - IDEAS-REGISTER.md:80 (IR-040, importers must survive bad files) is about outside libraries, not music files. IDEAS-REGISTER.md:195 is a health check of installed modules, not audio.
  - HV-050 (BACKLOG.md:106): no music file is ever changed. A read-only audit fits this rule.
  - Bitrate exists only as a stored or estimated number. app/src/library.rs:67 holds the field, library.rs:1389 estimates it from file size and length, and library.rs:1242 shows the column. app/src/collection.rs:405 and :683 expose it as a smart-playlist field. There is no spectral, true-peak, clipping, silence or mono analysis per file.
