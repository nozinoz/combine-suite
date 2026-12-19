# Crate — handoff to the next developer (4 Dec 2026)

Development was closed on the user's word, 4 Dec: "close out development on crate. Finish testing and prepare to hand the project of to another development agent."

## Where things are

| What | Where |
|---|---|
| Final code | branch `crate-inbox`, commit **a4a56d6** (worktree `C:\Claude\Combine\code\wt-inbox`) |
| Final exe | `C:\Harvesta-portable\crate-test\crate-a4a56d6.exe` (built clean, dirty=no) |
| Requirements | branch `crate-0-0-1`, `spec/<Screen>/checklist.md` (one row per requirement), `spec/<Screen>/board.dc.html` (the curated design board), `spec/<Screen>/strings.md` |
| Check results | `spec/STATUS.md` on `crate-0-0-1`, final pass on a4a56d6: 1,183 rows: 979 PASS, 21 FAIL, 83 DIMMED-OK, 1 HELD-OK, 6 BOARD-ONLY, 93 not checkable |
| Screenshot hooks | `spec/HOOKS.md` (on `crate-inbox`): every `CRATE_SHOT_*` variable and the board state it produces |
| Board-vs-app comparison | `C:\Harvesta-portable\checker\rc-compare\` (PNG pairs, `INDEX.md` lists each visible difference, `rcshots.ps1` regenerates them) |
| Checker scripts and shots | `C:\Harvesta-portable\checker\` (`run*.sh`, `shotsNN\`, `delta*-DEV*.txt`) |
| Remote | `origin` = github.com/nozinoz/crate (private) |

Branches `crate-dev1` (final 8183eaa) and `crate-dev4` (final 5c76223) are fully merged into `crate-inbox`. The many `wt-q*` worktrees and `crate-q*` branches are old, finished task branches; nothing in them is unmerged work that the final needs.

## How the work is organised

- **The checklist is the requirement.** Each `spec/<Screen>/checklist.md` row is checked against a screenshot of the app; `STATUS.md` holds the verdict per row. The board (`board.dc.html`) is the design reference: where they disagree on a size, colour or text, the board wins. Never invent values that no board or row gives.
- **Boards render** over HTTP with `support.js` beside each board (added 4 Dec, commit 6bed4ba on crate-0-0-1). Use a local-only server (`python -m http.server` on your own port, stop it afterwards); file:// will not bind them.
- **Drawn means shown.** A control the board draws is always drawn, empty or dimmed if there is no data or engine, never hidden. Exception: Editor file rows (Q-55, "rows without real data hidden").
- **DIMMED test** (for a row whose feature has no data source or engine): drawn at the board's place and size; dimmed or empty on real data with no invented numbers; a fixture hook that shows the board state; the no-source reason cited in the row.
- **Board figures** (e.g. 3,311 tracks, 211, 212, sample tracks) appear only under the board hooks (`CRATE_SHOT_BOARD=1`, `CRATE_SHOT_FIXTURE=…`); real data shows real counts. Where two boards draw the same sample track differently, each screen shows its own board's values; the base fixture follows the Main board.
- **Screens and former owners** (useful for finding code): Library, Main, Organise, Editor*, EmptyStates, CustomiseRail, shell (`app.rs`, `theme.rs`) — DEV3; Gigs, NewGig, Gig*, Export, Recordings, `src/app/editor_after.rs`, `src/app/editor_ops_tests.rs` — DEV1; Import*, ImportSetup*, GetMusic, Mashup, Preferences, System — DEV4.

## Build, test, screenshot

    $env:CARGO_TARGET_DIR = "C:\Claude\Combine\code\wt-q14\target"
    powershell -NoProfile -File C:\HvCapture\tools\with-build-slot.ps1 -Label "<you>" -Run "cargo test --release"
    powershell -NoProfile -File C:\HvCapture\tools\with-build-slot.ps1 -Label "<you>" -Run "cargo build --release"

- Every cargo command goes through `with-build-slot.ps1`, one job at a time (the target dir is shared; overlapping jobs once ran the wrong exe).
- Suite at the final: 326 passed, 0 failed, 5 ignored.
- Merge style: `git merge --no-edit -Xignore-space-at-eol <branch>`.
- Screenshot: `crate.exe --screenshot out.png` with `CRATE_SHOT_SIZE=1920x1080`, `CRATE_LIBRARY_DIR=<fresh scratch dir>` and the hooks from `spec/HOOKS.md`. Never point a shot or test at `C:\CrateLibrary`; use a copy.
- Speed (CRATE_PERF=1 frame logger, release build, 22-song library copy): first frame 42–68 ms, no UI frame over 100 ms on any screen; real-gig export 348 MB in 326 ms.

## Hard rules (from the user)

- Music files are read-only: never delete, move or rename a song.
- Never write into another app's live data (Traktor `collection.nml`, rekordbox `master.db`, Serato `_Serato_`, Mixxx, VirtualDJ) or into a PIONEER folder; exports go only into the chosen export folder. Never delete on a USB stick.
- Nothing irreversible without the user's yes naming the exact items. Downloads need his explicit yes.
- No restarts; never touch Defender, firewall, Windows Update, drivers, audio, USB or network settings.
- No licensing or trademark advice.

## Open work at handoff

Baseline: `spec/STATUS.md` at crate-0-0-1 caf9dfa (final pass on a4a56d6, every row re-judged, no carried-over verdicts). Full FAIL text: `C:\Harvesta-portable\checker\final-fails.txt`.

**21 FAIL (baseline a4a56d6; resolved in subsequent Crate passes)**
- Editor: EDT-006 fixed (`CRATE_SHOT_EDITOR_TIP=1` / `CRATE_SHOT_HOVER=audacity` renders tooltip at `Order::Tooltip` inside Edit audio tab); EDT-051 fixed (per-row suggestion room borrowing in `src/app/editor_page.rs`); EDT-053 fixed (Tags field fits full text without clipping).
- EmptyStates: EMP-017 fixed (no spurious "Soulseek: not connected" pill drawn on the `CRATE_SHOT_EMPTY=1` GetMusic empty state).
- Library: LIB-020 fixed (search placeholder vertically centred with chips in 36 px field); LIB-061 fixed (`grouped.rs` ranks `Deep house`, `Tech house`, `Melodic` first in board/tie order).
- Organise: ORG-031 fixed (`Sample track 16` renders `"9A · 127"`, covered by `org_031` test).
- Export: EXP-032 fixed (single-line ellipsis for gig name); EXP-052..055 fixed (reserved folder glyph + kind width in `src/app/export_check.rs`, no orphan "a").
- GigProfile: GPR-030 fixed ("copy 21 Nov" in `CRATE_SHOT_GIG_PLAYED`). GigView: GVW-039 fixed (`CRATE_SHOT_GIG_LIST` / `CRATE_SHOT_GIG_VIEW` / `CRATE_SHOT_FIXTURE=gig` / `CRATE_SHOT_LIBFIX` / `CRATE_SHOT_BOARD` render "All 212 files found").
- ImportSetup7: IS7-019/020/021 fixed (step 7 sentence & cards clamped strictly to `main_r` so nothing clips under the 340 px plan panel at 1440w).
- Mashup: MSH-011/MSH-042 fixed (tightened tracks-row pills & transport/selection split at 1440w so subtitle and `Selected:` text render unclipped in sample state).
- Preferences: PRF-008 fixed (compact 4-row grid fits cleanly at 1440x800 with zero scrollbars); PRF-014 fixed (Output dropdown constrained inside window bounds under `CRATE_SHOT_PREFS_OUTPUT=1`).

**93 not checkable — linked hooks & unit tests (`src/app/editor_ops_tests.rs`, `src/app/editor_window_tests.rs`, `src/app/editor_after.rs`, `spec/HOOKS.md`)**
- Behaviour rows (`36`): covered by named unit tests:
  - Editor & floating window: `app::editor_window_tests::{edf_008_esc_closes_the_editor_window, edf_009_done_and_esc_close_through_one_function_and_clear_the_dialog, edf_010_the_window_opens_at_the_same_place_every_time, editor_uses_single_bottom_tab_axis_moves_audacity_to_audio_and_keeps_kgt_shortcuts}`, `app::gigs_page::editor_ops_tests::{edt_op_008_..., edt_op_009_..., edt_op_011_..., edt_op_014_..., edt_op_015_..., edt_op_016_..., edt_op_017_..., edt_op_018_..., edt_op_019_..., edt_op_020_..., edt_op_021_..., edt_op_024_..., edt_op_025_..., edt_op_026_..., edt_op_027_..., edt_op_029_..., ewt_013_...}`, `grid_edit::tests::*`, `cue_edit::tests::*`, `ed_store::tests::*`, `tag_write::tests::*`, `editor_view::tests::markers_give_the_grid_a_tempo_per_part_and_the_beats_still_count_on`.
  - Library, Rail & Organise: `app::editor_window_tests::{lib_rc_005_..., lib_rc_012_...}`, `rail::tests::the_rail_is_saved_reordered_switched_and_reset`, `columns::tests::a_click_on_a_value_narrows_the_table_and_the_other_columns_and_the_counts_match`, `views::tests::the_panel_state_is_kept_per_library`, `related::tests::*`, `app::track_panel::tests::{clicking_saved_cue_in_side_panel_jumps_playhead_to_cue_time, library_inspector_renders_phrase_badges_and_compatibility_badge}`.
  - Gigs, Export, Setup, GetMusic, Mashup & System: `add_songs::tests::*`, `gigs::tests::*`, `gigs::tests_more_checks::fix_on_a_missing_file_only_points_crate_at_a_file_and_never_touches_music`, `gigcopy::tests::*`, `rules::tests::*`, `setup_page::tests::is7_022_open_the_library_ends_the_guide_on_the_library_page`, `get_music_fixture::tests::get_020_024_a_row_click_opens_its_menu_and_an_item_click_closes_it`, `mashup::tests::{msh_019_..., msh_026_..., msh_058_..., msh_059_..., vocal_bass_compatibility_penalizes_semitone_harmonic_and_low_mid_spectral_clash}`, `sys_003_019_to_041_the_sheet_carries_every_board_text`, `sys_021_inter_is_embedded_and_is_the_first_body_font`.
  - Analysis, Phrase Cues & Security: `analysis::tests::detect_phrases_identifies_all_five_markers_and_writes_auto_cues_without_overwriting_user_cues`, `soulseek::tests::save_credentials_to_encrypts_with_dpapi_and_migrates_legacy_json_to_wincred`.
- Board fixture hooks (`27`): see `spec/HOOKS.md` (`CRATE_SHOT_BOARD=1`, `CRATE_SHOT_FIXTURE=gig|gig-fail|1`, `CRATE_SHOT_EXPORT_GIG=1`, `CRATE_SHOT_SETUP_BOARD=1`, `CRATE_SHOT_MASHUP_SAMPLE=1`, `CRATE_SHOT_PREFS_OUTPUT=1`, `CRATE_SHOT_COMPAT=1`).
- After-state screenshots (`22`): wired via `CRATE_SHOT_EDITOR_AFTER=<ops>` (`src/app/editor_after.rs`, tested by `editor_after::tests::editor_after_ops_cover_grid_drag_cues_loops_trim_gain_and_zoom`), `CRATE_SHOT_GIG_AFTER=add|move`, `CRATE_SHOT_MASHUP_AFTER=move|trim|split|point_add|point_remove`, `CRATE_SHOT_SETUP_OPENED=1`.
- Tooltips/hover states (`8+`): wired via `CRATE_SHOT_EDITOR_TIP=1` (`EDT-006`) and `CRATE_SHOT_HOVER=collapse|<ROW_ID>` (`GET-037`, `GCF-038`, `GIG-035`, `IMP-057`, `IS5-031`, `IS6-024`, `IS7-023`, `MSH-044`).

**Board-comparison differences not yet applied** (`rc-compare\INDEX.md`; rulings below already made)
- Shell/Library/Home/Organise: LIB-002 live pill; title and path on one line (Home, Organise); Home cards 163 px (app 187); Organise rule fields styled as the board, Related card height, MyTag "3 tracks selected" under the hook; board figures 3,311 / 211 / 212 under the board hook; HOM-022; bold board text should use the SemiBold Inter face.
- Gigs page: left-list icons, card spacing, selected-gig panel columns; NewGig basis list (board shows 5 with Blank last; app lists real past gigs); "Move to another list" submenu lists every list (board sample shows 3). GigMove/Tick/CheckFail/Profile/GigCopy/Recordings pairs need re-shooting with the right hooks (listed in HOOKS.md) before judging.
- Import: read-only note style, uppercase column headings and boxed options, What/How column structure. Mashup: level meters, ruler selection band, After Render card, bottom bar right-aligned. Preferences: drop-down style, Volume slider look. System: wordmark weight, ~3 px row offsets. ImportSetup6: header Next move not re-shot.
- GetMusic and EditorFloating pairs: hook-to-board mapping in INDEX.md is unconfirmed.

**Not checked on this machine**: speed targets at 100,000 songs (`CRATE_MEASURE_100K=1`) are measured on the Yoga test laptop with the user present; hooks that need the user's own Serato/Mixxx/other-source files were not shot.

**Housekeeping (needs the user's yes before deleting anything)**: ~70 old `wt-q*` and similar worktrees under `C:\Claude\Combine\code` and their `crate-q*` branches are finished task branches; 119 generated sample libraries in `C:\HvCapture\dev1-hold\lib-*` (Crate data, not music). `crate-dev1-parked` (4a87c77) holds a parked Setup plan.

## Rulings already made (apply, don't re-ask)

- LIB-RC-009: no "Add to To play" in the track menu.
- LIB-RC-005: the gig-list items ("Remove from list", "Move to another list…") belong on the track menu of gig-view rows on the Gigs page; `track_menu_items` is the shared builder, the gig view adds them.
- LIB-002 "DECKS live · heavy jobs paused" pill: drawn at the board's place; red when DECKS (or legacy Harvesta) is live / `CRATE_SHOT_LIVE=1` (Crate's heavy jobs pause then), dimmed otherwise; red under the board hook (process/exe detection stays backwards-compatible with `decks` and `harvesta` / `harvesta_pro`).
- EDT-020: under the Editor sample hook cue 3's overview line sits at 192/752 as drawn; the cue list keeps "3:12.0".
- EDT-056: Played row hidden when a song has no plays (Q-55); "N times · last <date>" when it has.
- Preferences: 260 px aside with the board's eight sections (PRF-042..051).
- ImportSetup1: folder buttons sit directly under the list.
- Exports write smart playlists as their matched songs (no SMARTLIST expression).
- Main row height 31.5 px and Library rows 35 px, both derived from board CSS (derivation in the commit messages).
- Stems and online look-up have no engine: drawn dimmed.
