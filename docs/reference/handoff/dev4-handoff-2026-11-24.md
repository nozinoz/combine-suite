# DEV4 handoff, 24 Nov 2026

DEV4 = a Harvesta v1 developer under Packaging (stems area: stems.rs, stemjobs.rs, livestems.rs, stemdeck.rs; HV-137/138/145/173/178/142/139; throwaway test builds; narrow jobs). All work arrives as messages from Packaging.

## Standing rules (keep)
- Never force-push. Branch pushes only. Nothing merged into the final 1.1 line before the user's morning look.
- Every cargo build or test: `powershell -NoProfile -File C:/HvCapture/tools/with-build-slot.ps1 -Label "DEV4 ..." -Run "powershell -NoProfile -File C:/HvCapture/<script>.ps1"`. Scripts set `CARGO_TARGET_DIR=C:/HvCapture/wt-rc102/app/target`, cd to the worktree's `app`, run `../tools/asio-probe/build-asio.ps1 -AsioSdk C:/SDK/ASIOSDK test --release --features asio,stems [filter]`. A `--` argument is eaten; output files can be UTF-16 (`grep -a`).
- Read full-suite counts at each branch tip before pushing. Any test that calls `rt.process` or the engine takes `crate::workpool::STALL_LOCK` for its whole body. If the breaker test fails, capture the assertion text ("n decks") and tell Packaging.
- Tell Packaging BEFORE any cargo clean or delete under `C:\HvCapture\wt-rc102`.
- Verify "reverted/fixed/merged" claims in git, naming the commit. Only the Release Gate session runs `tools/release.ps1` or publishes.
- Product behaviour must not depend on `HARVESTA_*` env vars; test-only switches go through `crate::build_info::env_override` (honoured only by a test build).
- Music files are read only. No hardware, no X1/DB2 sends, no network calls by me.
- Planning docs go to `C:\Claude\Combine\1-planning` (nozinoz/harvesta-planning, main; commit and push). Never write the code repo's `reference/`.
- Frugal plan: Sonnet, call caps, short reports. Commits end `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. No licence advice, no trademark checks, never generate images. Names: suite Combine, synth Bloom, sampler Forage.
- Don't touch looprec.rs, x1.rs, glide or loop-key code (DEV1/DEV3 own them) unless a job names them.
- Bash tip: heredocs with apostrophes break; write scripts with the Write tool, then run them.

## 1. Heat work (HV-139), all branches pushed, none merged
| Branch | Tip | Suite | What |
|---|---|---|---|
| `v1.1-heat-levels` | cbb6e0b1 | 1221/0/67 | levels wired: waveform detail, animation, background analysis, background stem separation, stem preview; `heat_allows`, `Shed::in_effect`, analysis held at level 3 |
| `v1.1-heat-hold` | 93ae6461 | 1224/0/67 | hold at 85 C (off at 83 C, or level 3+), `hold_gate` 120 s cap, override, `heat_hold` log lines |
| `v1.1-heat-slope` | 958919a7 | 1229/0/67 | slope governor: pause when the temperature rises 5 C in 5 s, via the child's play/idle and slow/full protocol |
| `v1.1-heat-slope2` | 0e130c08 | 1232/0/67 | adds the temperature trigger: pause at or above 90 C, resume at 86 C and not rising; PAUSE_MIN 6 s, PAUSE_MAX 30 s, REST 30 s |
| `v1.1-heat-lowthread` | 04a48679 (919e090e before) | 1238/0/67 | `--low-threads` child flag: a quarter of the cores (1 or 2) when the processor is 85 C or more and a deck plays; "Start at full speed" requeues at the front; test-only `HARVESTA_LOWTHREAD_TEMP` (30 to 120 C); `heat_lowthread` health line at every start |
Test builds (local throwaway branches, not pushed): `int15-build` d138aebf (C:\HvCapture\int15), `int16-build` bc1c05cf (int16), `int17-build` b65e2ca3 = int16 + lowthread, version 1.1.0-int.17, exe `C:\HvCapture\int17\harvesta_pro.exe`, sha256 e990723847c5934bf4c59fcb5252304b1f72441173c8af8860e35cc2379d2fa9, `--build-info` dirty=no, suite 1239/0/67.
Facts from the Yoga proofs (hv139i12 to i15): the decks and loops alone plateau near 91-92 C when heat-soaked; a separation start takes the processor from about 79 C to 96 C in about 10 s (the start spike); the 85 C hold never fired in time; the slope pauses were too short against a plateau. The Pacer/slow protocol is the only way the separation child is slowed (play/idle, slow/full); threads are fixed when a session opens, hence the low-thread start. **Pending: Harvesta-test runs the int.16 / int.17 proof once. Merge only if the Yoga stays under 93 C; if int.17 still goes over, no more iterations: numbers plus the low-thread cost go to Strategy.** Not tried on the Yoga: slope2, lowthread.
Notes written (planning repo, `reference/research/stems/`): heat-guard-defer-2026-11-24.md (d411748), heat-guard-preempt-2026-11-24.md (65984c2), heat-slope-options-2026-11-24.md (05834b7).

## 2. Loop work (unmerged, awaiting the user's look)
`v1.1-loops-fixes` 56f643d5 (suite 1150/0/63); `v1.1-loop-inherit2` 34114220 (1153); loop key inheritance uses `keymatch::heard_key`, Ext + `dub_from_main` counts as a deck's own sound. Neither tried on the Yoga since the fix.

## 3. HV-195 (unmapped MIDI controller note)
`origin/v1.1-hv195-unmapped` 2b27473b, off `v1.1-integration` bb3ab60d; 2 files (pregigfix.rs, ui_firstrun.rs), +65/-3; suite 1137/0/62. A Note-level "Unmapped MIDI controller (port)" with no fix. Unmerged.

## 4. HV-180 (MusicBrainz metadata) design and steps
Design note: `reference/research/hv180-musicbrainz-design-2026-11-24.md` (c6f4af6).
- A1 `origin/v1.1-metadata-a1` eef9f8bb (off v1.1-integration + merged `origin/v1.2-metadata` a429e0c4; suite 1176/0/62): AcoustID, fingerprint.rs, rubato/realfft/rusty-chromaprint removed. Version 1.1.0-meta.1.
- A2 `origin/v1.1-metadata-a2` 5678c7f4 (suite 1167/0/62): Discogs removed (token, Host::Discogs, panel, cache). `related.rs` keeps the offline similar lists (Packaging's decision).
- B `origin/v1.1-metadata-b` ba8b2863 (suite 1172/0/62): `allowed_url`, `with_backoff` (5/15/45 s), User-Agent `Harvesta/1.1` with no contact, covers budget 500 MB (`cover_fits`, `covers_used`), estimate 3 requests per song.
- User ruling (relayed): send only artist, title and an already-known release id; never audio, paths, file names beyond tags, user or machine names, emails, library stats; 1 request/s; backoff on 503; library-wide run OFF by default with a warning; clearable per track; never overwrite what the user typed.
- NOT done: a release id read from file tags (Harvesta reads no such tag); the real-network check (Step C: 3 non-library test strings on the mini PC, allowed only after the user's look); "Clear covers". Open user questions: the no-contact User-Agent risk, the 500 MB default, whether the HV-181 offline lists stay (Packaging says keep).

## 5. Notes written today (planning repo) and status
1. `reference/requirements/specs/loopdeck-sooperlooper-ideas-2026-11-24.md` (58519a0, revised f0d51bb): DONE. Ideas 3-12 only (the user did not take 1 multi-step undo/redo or 2 undo cancels pending). Rule from Strategy: S with no conflict goes to 1.1 (each with its own acceptance), M/L or an open conflict to 1.2. 1.1: ramps on start/stop/mute/undo (a click I found: no ramp), 4 (stored position), 7 (frame-exact test), 9b (solo), 10a (per-row decay), 12a (WAV export). Rest 1.2; 11 not scheduled. Four open user questions at the end of the note (hold time, mute on beat, decay cap, Once from the top).
2. `reference/research/loopdeck-fx-routing-2026-11-24.md` (82984d1, 6c9dcca, f0d51bb): DONE, READ-ONLY. User rule: per-loop FX1/FX2 flags are the truth; the deck buttons are set-all plus an indicator (off / partial "FX1 2/5" / on); press from off or partial = all loaded loops on; all on = all off; empty rows do not count; a new loop inherits on only if fully on. Design: four fixed buses per Loop Deck (dry, FX1, FX2, both), at most four extra instances, 0 audio-thread allocations, no added latency, CPU unmeasured, flags in `Lane` (not in the loop store; recommend not saved with loops; the session file would hold them). Size M to L. Nothing built.
3. `reference/research/patterndeck-engine-design-2026-11-24.md` (0db22e5): DONE. Part 1 eight-lane step engine (about 300 to 430 calls); Part 2 generated kit cost, bench plan, recommendation (shipped Fischer kit default; second kit baked, Plaits for kick/snare/hats, io-808 for the rest; `stmlib` is an empty submodule in the clone: fetch and read its licence before any port). Pattern Deck is 1.2. User gave freedom on the sound source.

## 6. Local branches and worktrees (nothing to delete without Packaging's say-so)
Worktrees under C:\HvCapture: wt-meta, wt-low, wt-int15, wt-int16, wt-int17, wt-hv195, wt-slope2, wt-heathold, wt-heatslope, wt-heatlv, wt-loopfix, wt-inherit, wt-inherit2; older scratch: wt-keybench, wt-heat, wt-x1loops, wt-int6. wt-rc102 is the shared build target (tell Packaging before clean/delete). Local-only branches: int15-build, int16-build, int17-build. Edit scripts C:\HvCapture\*_edit.py, build scripts lf-*.ps1.

## 7. Next steps in order
1. Wait for Packaging: the int.17 Yoga proof result; then the user's morning look.
2. After the look: HV-180 Step C (one real check, 3 non-library strings), then "Clear covers" and the tag release id if wanted.
3. HV-190 Photon bench (held; harness prepared; run only when the Yoga is free); HV-145 Yoga results; HV-142 museval scoring (paused at 14 of 50); the 36-track rough-pass scoring.
4. If Strategy approves the 1.1 Loop Deck items: ramps first, with a click test.
5. No build for the FX note, the SooperLooper items or the Pattern Deck until Packaging sends a job with a size and cap.
