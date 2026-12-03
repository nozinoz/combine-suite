# Editor rows DEV1 could not reach with a test (for DEV3)

DEV1's named tests for the Editor behaviour rows are in `src/app/editor_ops_tests.rs` (module `app::gigs_page::editor_ops_tests`, run `cargo test editor_ops`). They use the public functions of `cue_edit`, `ed_store`, `grid_edit`, `autogrid`, `Beats` and `tag_write`.

| Row | Test |
|---|---|
| EDT-OP-008 | `edt_op_008_dragging_the_grid_sideways_moves_every_beat_together_and_saves_on_release` |
| EDT-OP-009 | `edt_op_009_downbeat_here_makes_the_beat_at_the_playhead_beat_one_and_the_bars_renumber` |
| EDT-OP-011 | `edt_op_011_re_analyse_replaces_the_grid_with_the_result_as_a_grid_edit_that_keeps_the_grid_before` |
| EDT-OP-014 | `edt_op_014_a_pad_selects_its_cue_and_the_playhead_goes_to_it_an_empty_pad_selects_the_empty_slot` |
| EDT-OP-015 | `edt_op_015_add_at_playhead_fills_the_selected_slot_or_the_first_empty_one_and_is_saved` |
| EDT-OP-016 | `edt_op_016_snap_to_grid_moves_the_selected_cue_to_the_nearest_beat_and_saves_it` |
| EDT-OP-017 | `edt_op_017_delete_removes_the_selected_cue_and_the_pad_is_empty_again` |
| EDT-OP-018 | `edt_op_018_renaming_the_selected_cue_is_kept_and_a_long_name_is_cut_at_80` |
| EDT-OP-019 | `edt_op_019_the_type_select_sets_each_of_the_six_types_in_the_library` |
| EDT-OP-020 | `edt_op_020_a_colour_swatch_sets_the_cue_colour_and_the_pad_flag_and_overview_follow` |
| EDT-OP-021 | `edt_op_021_dragging_a_flag_moves_that_cue_only_and_its_time_is_kept` |
| EDT-OP-024 | `edt_op_024_in_and_out_set_the_loop_start_and_end_at_the_playhead` |
| EDT-OP-025 | `edt_op_025_save_as_cue_stores_the_loop_as_a_loop_cue_in_the_selected_slot` |
| EDT-OP-026 | `edt_op_026_trim_start_end_and_clear_are_kept_in_the_library_and_the_file_is_not_cut` |
| EDT-OP-027 | `edt_op_027_gain_in_db_is_kept_in_the_library_and_a_measured_value_fills_it` |
| EDT-OP-029 | `edt_op_029_zoom_steps_through_4_8_16_32_64_beats_and_stops_at_both_ends` (the step list only: the bar-line-only drawing at 64 is painter code) |
| EWT-013 | `ewt_013_cancel_writes_nothing_a_preview_is_read_only_and_makes_no_backup` (the dialog's Cancel button itself is UI) |

Not reachable through the API (they live in the drawn window, `editor_page.rs` / `editor_audio.rs` / `track_menu.rs`); DEV3 to give each a function a test can call, or a unit test with an egui `Context` run:
- EDF-008 (Esc closes the window): `done = key_pressed(Escape) && !editor_audio::active()` is inline in `editor_page.rs:205`.
- EDF-009 (Done closes): the button handler is inline.
- EDF-010 (window keeps its position when reopened): egui window memory, no function.
- EDT-009 (audio mode: Discard / Back to grid and cues / Save as new file each leave audio mode): state in `editor_audio`, no pure transition function.
- EDT-OP-029 (drawing at 64 beats shows only bar lines): `editor_view.rs:442` is painter code.
- LIB-RC-005, LIB-RC-012 (Library menu items; closing on click elsewhere or Esc): `track_menu.rs`, egui popup behaviour.

## Headless window tests (4 Dec)
EDF-008, EDF-009, EDF-010, LIB-RC-005 and LIB-RC-012 are now named tests in `src/app/editor_window_tests.rs` (app built with `CrateApp::with_ctx` on a plain egui Context, frames run with `Context::run_ui` and key or pointer events).
