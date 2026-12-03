# DEV3 rows a still could not show: the hook that reaches each, or the test that covers it

Every row of `C:\Harvesta-portable\checker\nc-DEV3.txt`. (a) = a `CRATE_SHOT_*` hook or state (also in `HOOKS.md`); (b) = behaviour, with the unit test named; "no test yet" says so plainly.
Hooks are used with `--screenshot <png>` at 1440 x 800. "Fixture" = `CRATE_SHOT_FIXTURE=1` on an empty library: it imports the 267-song sample collection, so playlists, BPM, key and genres exist.

## Customise the rail
| Rows | Answer |
|---|---|
| RAIL-017, 018 | (a) `CRATE_SHOT_RAIL_ALL=1` (implies the dialog) is the board's all-on state. The muted rows under "Not in the rail" are drawn only when an item is switched off; `CRATE_SHOT_RAIL_MENU=1` then the switch is an interaction (no still of it). |
| RAIL-020, 021 | (b) `rail::tests::the_rail_is_saved_reordered_switched_and_reset` (order, Home first / Prefs last, switch off and on, reset). |

## Editor
| Rows | Answer |
|---|---|
| EDT-004, 054 | (a) `CRATE_SHOT_EDITOR=1` `CRATE_SHOT_EDITOR_TAB=info` `CRATE_SHOT_EDITOR_FIELDS=1`: header chip "edited in Crate only", amber Genre / Composer / Colour / Grouping / Tags with the dot. |
| EDT-053 | (a) same hook: Composer "A. Composer", Colour "Amber", Grouping "Warm-up", Tags "vocal, groovy, sunset", Genre "Deep house". Other values are the song's own (not the board's mock values). |
| EDT-006 | tooltip only (hover); text is in `editor_page.rs`; no still, no test. |
| EDT-009, 062 | behaviour, no test yet. |
| EDT-026 | (a) `CRATE_SHOT_EDITOR=1` `CRATE_SHOT_EDITOR_TAB=loops` `CRATE_SHOT_EDITOR_HEAD=288000` puts the playhead at the sample loop "Loop 16 beats". |
| EDT-050, 051 | Look up online has no source behind it (decision for Strategy); stays dimmed. |
| EDT-086 | (a) `CRATE_SHOT_EDITOR=1` `CRATE_SHOT_EDITOR_TAB=format` `CRATE_SHOT_EDITOR_PRESET=4` (Custom, with Format / Quality / Rate). |
| EDT-094, 096..103 | (a) `CRATE_SHOT_EDITOR=1` `CRATE_SHOT_EDITOR_AUDIO=1` `CRATE_SHOT_EDITOR_EFFECT=<name>`: Fade in, Fade out, Normalise, Gain, Tempo, Pitch, Reverse, Noise reduction, De-click, Spectral repair. |
| EDT-OP-001..006 | (b) `grid_edit::tests::nudges_scales_and_shifts_stay_in_range`, `an_edit_keeps_the_old_grid_as_grid_before_and_gives_the_new_one_frames`, `halving_then_doubling_in_the_library_restores_the_grid_and_each_edit_keeps_its_before`; Tap: `cue_edit::tests::taps_give_the_tempo_and_a_first_tap_gives_none`. |
| EDT-OP-007 | (b) shifts: `grid_edit::tests::nudges_scales_and_shifts_stay_in_range`. |
| EDT-OP-008, 009, 011, 012 | pointer or analysis behaviour, no test yet (a variable grid is refused: `grid_edit::tests::a_variable_grid_is_not_edited`). |
| EDT-OP-014..021 | (b) `cue_edit::tests::a_cue_put_renamed_recoloured_moved_and_deleted_is_read_back`, `the_first_empty_slot_is_chosen_unless_one_is_given`. Pad selection and the flag drag are pointer behaviour (no test). |
| EDT-OP-024..027 | no test yet (loop in/out, loop save, trim, gain are stored through `ed_store`). |

## Editor floating, write tags
| Rows | Answer |
|---|---|
| EDF-008, 009, 010 | window behaviour (Esc, Done, position); no test yet. |
| EWT-013 | Cancel writes nothing: no test of the button; the write itself is `tag_write::tests::a_library_copy_is_backed_up_previewed_and_written_and_a_music_file_is_refused`. |
| EWT-014 | (b) same test, plus `a_verified_write_clears_the_edited_marks_through_the_library_and_a_refused_one_keeps_them`. |

## Library
| Rows | Answer |
|---|---|
| LIB-013..016 | (a) Fixture: the tree shows _LOOPS, _RECORDINGS, afro, beaport22 deep, legacy mixtape, Preparation with counts. |
| LIB-020, 026 | (a) `CRATE_SHOT_SEARCH="bpm:120-128 key:8A"` types into the search box: chips and "filtered by search". |
| LIB-025, 072, 073 | (a) `CRATE_SHOT_PANEL_CLOSED=1` is the collapsed strip. Toggle and restart: `views::tests::the_panel_state_is_kept_per_library`. |
| LIB-033 | Unverified shows with the fixture's songs once files exist; "Analysed" needs analysed songs. Not reachable by a hook yet. |
| LIB-055 | (a) `CRATE_SHOT_VIEW=columns` `CRATE_SHOT_COLUMNS_PICK=1` (first Genre and first Key value selected). |
| LIB-056 | (b) `columns::tests::a_click_on_a_value_narrows_the_table_and_the_other_columns_and_the_counts_match`. |
| LIB-060, 064 | (a) `CRATE_SHOT_FIXTURE=1` `CRATE_SHOT_VIEW=covers` (or `grouped`) `CRATE_SHOT_PICK=data`: the picked song has the blue outline / selected fill. |
| LIB-068 | (a) `CRATE_SHOT_PANEL_WAVE=1` with a picked song: 90 bars, 30 blue. |
| LIB-RC-005 | gig-list items belong to DEV1's screens (GigTick); `CRATE_SHOT_TRACK_MENU=ticked` for the menu. |
| LIB-RC-012 | menu close behaviour, no test. |

## Main
| Rows | Answer |
|---|---|
| HOM-011 | (a) `CRATE_SHOT_PAGE_HOME=1` `CRATE_SHOT_INBOX=1` shows the Inbox card with twelve sample arrivals ("12 new arrivals"). |
| HOM-017 | Sample row under CRATE_SHOT_BOARD (see HOOKS). |

## Organise
| Rows | Answer |
|---|---|
| ORG-017 | (a) `CRATE_SHOT_PAGE_ORGANISE=1` `CRATE_SHOT_MYTAG_SAMPLE=1` makes the group "Vibe" with peak, opener, vocal, dub, closer, warm, sing-along. |
| ORG-020..025 | (a) `CRATE_SHOT_FIXTURE=1` `CRATE_SHOT_PAGE_ORGANISE=1` `CRATE_SHOT_PICK=data`: Related to a song with tempo and key, five rows with %, key, BPM, ▶. Logic: `related::tests::*`. |

## 3 Dec additions
| Rows | Answer |
|---|---|
| EDT-OP-010 | built: "Set marker" adds a marker at the beat nearest the playhead (up to 8, kept in the library as an `analysis` row `markers`), the tempo and Move controls then edit the part of the grid under the playhead; "Delete marker" removes the marker whose part holds the playhead. Tests: `editor_view::tests::markers_give_the_grid_a_tempo_per_part_and_the_beats_still_count_on`, `ed_store::tests::downbeat_trim_gain_and_lock_are_kept_and_read_back`. The metronome click still follows the first part of the grid. |
| EDT-029/034..043/045/073..080 | `CRATE_SHOT_EDITOR_STEMS=on|off|working` (HOOKS.md). |
| EDT-050/051 | `CRATE_SHOT_EDITOR_LOOKUP=discogs|beatport|musicbrainz` (HOOKS.md). |
| EDT-022/025/033/067 | `CRATE_SHOT_EDITOR_SAMPLE=1` (HOOKS.md). |
