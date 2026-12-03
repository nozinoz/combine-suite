# Trellis T1: the core library (V2-T1), results

This is task T1 of [trellis-v1.md](trellis-v1.md). DEV2 built it on 14 Nov 2026, on the mini PC.
- **What it is:** a standalone Rust crate, `trellis_core`, about 1,500 lines with its tests. It uses the standard library only and copies no Harvesta code.
- **Where it is:** outside the repo, in `C:\Claude\ArtCraft\v2-measure\t1-trellis-core\` (`src\*.rs`, `SOURCES.txt`).
- **Tests:** 30 unit tests, all passing (`cargo test --release`, 0.02 s).

## 1. What it contains

| Module | What it does | Spec |
|---|---|---|
| `grid` | Grid snapshot: sample rate, markers (frame, tempo) each holding until the next, bar phase, revision. Frame and beat conversion and back; ticks of 1/960 beat; the next bar line at or after a beat (four beats from the bar phase) | 2.2 Grid snapshot, 2.4, 3.6 points 2–3 |
| `model` | The section: version, song facts, grid, two slots (effect id, versions, sound revision, state hash, rest values), overlays (a list, one "default"), up to ten lanes (Filter, Amount, OnOff, Setting 1–3, StemMute 1–4), segments, events (position in ticks, audio anchor, value, Step/Linear, Hand/Program). `validate()` names the damage (version, duplicate lane, event outside its segment, out of order, value outside 0–1, over 400 events, beat lane with no grid, bad grid). `Lane::replace_stretch` for touch-mode re-recording | 2.2, 2.3 damaged section, 3.2 take |
| `eval` | A lane's value as a function of position: none outside segments, the first value before the first event, a straight line after a Linear event, a hold after a Step, the last value held to the segment's end. `LaneCursor`: the audio thread's form, with no allocation, constant time forward and a binary search after a jump. `block(p0, p1)` gives a block's start and end values, and for switches the first change inside the block with its place (0–1). A segment edge counts as a change | 3.3, 3.4 |
| `thin` | Knob passes: Douglas-Peucker in a space scaled by the value tolerance (1%) and the time tolerance (1/16 beat). Over the 400-event cap, a greedy version keeps the best 400 points. Switch passes: snap to 1/16 beat (a setting), drop repeats | 2.2 size limits, 3.2 thinning and snap |
| `repin` | After a grid edit, each event goes through the old grid to a frame and through the new grid to a new tick. The anchor is the check: more than one block (512 frames) apart, and the anchor wins and the section is marked "check". Audio-locked lanes are untouched. The new grid is stored as the snapshot. A report gives counts and the largest shift | 2.4 |
| `hand` | One `LaneHand` per lane: FOLLOW / HAND / STILL, plus no state while clean. Movement threshold 1.5%; a button press always counts. The still wait (default 4 beats) is counted in beats played forward only. The return is at the next bar line at or after the end of the wait. "Back to overlay", clean, overlay on and eject are handled. `output()` gives owner and value (hand, then overlay, then rest), with an optional glide setting | 3.4, 3.6 |

## 2. The T1 tests in the spec's list

| Spec test (T1 row) | Test | Result |
|---|---|---|
| Values at known positions | `values_at_known_positions` (ramp, hold, open end, gap, step) | pass |
| Same output at three tempos | `the_same_moves_at_three_tempos` (116.6, 124 and 131.4 BPM; 5 positions each) | pass |
| Thinning keeps shape within tolerance and under the cap | `a_smooth_sweep_keeps_its_shape_with_few_points` (16 beats read every block: under a fifth of the points, every reading within the combined tolerance); `a_jump_stays_a_jump`; `switches_snap_and_lose_repeats`; `a_ten_minute_wiggle_ends_under_the_cap` (51,679 readings to 400 events) | pass; see finding 1 |
| Re-pin keeps a move on the same sound within 1 ms after a grid shift | `a_shifted_grid_keeps_each_move_on_the_same_sound` (first beat moved 37 ms and tempo 124 to 123.9: every event within 1 ms, and the value heard at a frame is unchanged); `when_the_anchor_disagrees...`; `audio_locked_lanes...`; `repinning_there_and_back...` (within one tick, multi-marker grid) | pass |
| State machine, every row of 3.6 | FOLLOW to HAND (the value jumps); HAND to HAND (the wait restarts); HAND to STILL; STILL to FOLLOW at the bar line; STILL to HAND; back to overlay from HAND and from STILL; clean; overlay on; eject | pass |
| The 17.3 to 24 example | `the_spec_example_stop_at_17_3_back_at_24` | pass |
| Pause, seek, loop | `a_pause_does_not_count_as_still` (also reverse); `a_seek_keeps_the_count_and_takes_the_bar_line_from_the_new_place`; `inside_a_loop_the_return_comes_at_the_loop_start_bar_line` | pass |
| (extra) Per-lane independence, outside a segment, jitter, glide | `lanes_are_independent`, `outside_a_segment_the_return_is_to_rest`, `jitter_under_the_threshold_is_not_a_hand`, `a_glide_setting_slides_back_over_a_beat` | pass |
| (extra) Cursor equals the function through play, seeks, loops and reverse; a switch placed inside a block | `the_cursor_agrees...`, `a_switch_inside_a_block_is_placed_at_its_offset` | pass |
| (extra) Damaged section refused with its reason; touch-mode replace | `a_damaged_section_is_refused...`, `replacing_a_stretch_keeps_the_rest_of_the_lane` | pass |

## 3. Findings for the spec (decisions for V2.0 REQ, and the user where marked)

1. **The 400-event cap and a long fast wiggle.**
   - Ten minutes of a knob wobbling about once a beat (51,679 readings) is thinned to exactly 400 events. A lane can't hold about 1,200 wobbles in 400 points, so the shape is lost: the worst value error is 0.77.
   - The spec says "must still end under the cap"; it does, but the take no longer sounds like the hand.
   - Proposal: make the cap a density (for example 400 events per 16 bars), or store a fast wiggle coarse with a warning on the tab. The store limit stays per lane.
2. **The thinning tolerance.**
   - "About 1% and about 1/16 beat" is used as one combined tolerance: a reading is close enough if it is inside the ellipse of the two.
   - On steep parts, the value error alone can reach about 1.04% of the range, because the time tolerance absorbs the rest.
   - If the spec means 1% in value always, the time tolerance must not count; that keeps more points.
3. **A wait that ends exactly on a bar line returns at that bar line** ("at or after", 3.6 point 3).
   - Example: a hand stops on beat 16 and is back at 20, four beats later, not eight.
   - Confirm that is wanted, or use "after", which would give 24 in the same example.
4. **Loops and the return.**
   - The next bar line is taken from where the deck is after a loop jump. So a hand on a lane in a bar-aligned 4-beat loop returns at the loop start, once the wait (counted in beats played forward) is over.
   - In a loop that holds no bar line (for example 2 beats starting on beat 2 of a bar), the bar line never arrives. The hand keeps the lane until the loop is left or "back to overlay" is pressed.
   - Proposal: inside an active loop, count the loop start as a bar line. A decision is needed.
5. **A seek while STILL** takes the next bar line from the new position, so the wait does not start again. That is a reading of "not thrown by seeks"; confirm.
6. **Segment edges carry no audio anchor.** Events have anchors, but segment start and end are converted through the grid only. When the anchor wins for an event, the edges and the event can disagree, and the event is clamped inside its segment.
   - Proposal: store an anchor for each segment edge too (two numbers per segment).
7. **A segment's start or end is a change for a switch lane.** The control goes to or from the panel state there, so the player must place it inside the block like an event. The cursor reports it that way.
8. **Before the first beat.** Positions before the grid's first marker get negative ticks, by extending the first tempo backwards. A move in a song's intro, before the first beat, works the same way.
9. **Tick size.** One tick is about 0.5 ms at 124 BPM. A re-pin round trip through a second grid comes back within one tick, so whole ticks don't drift through repeated saves.

## 3a. Changes after V2.0 REQ's answers (14 Nov 2026)

V2.0 REQ answered findings 1–7: 2, 3, 5 and 7 stand as built; 1, 4 and 6 are now built. 34 tests pass (4 new).

| Answer | What changed | Tests |
|---|---|---|
| 1: a density cap, 400 events per 16 bars; coarser with a warning if still over | `CAP_WINDOW_TICKS` (16 bars of 4 beats). `validate()` counts events per 16-bar window instead of per lane. `thin_knob_report` thins to the tolerance, then any window still over 400 keeps its best 400 points, and `coarse_windows` tells the tab to warn. The ten-minute wiggle now keeps 7,151 events, at most 386 in any 16 bars, with no coarse window, inside the combined tolerance everywhere. A take with 40% jitter on top keeps 400 in each window and reports 20 coarse windows | `a_ten_minute_wiggle_keeps_its_shape_under_the_density_cap`, `a_take_too_dense_for_the_cap_is_kept_coarser_and_counted`, and the 401-events-over-two-windows case in `a_damaged_section_is_refused...` |
| 4: the loop start counts as a bar line | `Block` carries the active loop's span. Inside a loop where the next grid bar line is at or after the loop end, the next bar line is the loop start, and landing on it after the loop jump gives the lane back | `a_loop_without_a_bar_line_gives_the_lane_back_at_its_start` (2-beat loop from beat 2: the wait ends at 2.5 in the third pass, back at the next pass's start); `a_bar_line_inside_the_loop_still_comes_first` (6-beat loop from 2 holds bar 4: back at 4) |
| 6: audio anchors at both segment edges | `Segment` has `start_anchor` and `end_anchor` (None when written without one). A re-pin moves the edges like events: through the grids, or by their anchor when they disagree by more than a block, and then the section is marked "check". `replace_stretch` keeps the outer anchors of the pieces it cuts | `segment_edges_stay_on_the_same_sound_and_follow_their_anchors` |

Note on answer 2 (the combined tolerance, accepted): in the jitter-free wiggle, one reading's value error is 10% of the range. That reading still lies within 1/16 beat of the kept line, on a steep stretch, so it is inside the combined tolerance. That is what "combined" means; it is recorded here so it isn't a surprise later.

## 4. Not in T1 (later tasks)

- **Storage in Crate's record (T2).** The data model here maps one to one onto the section of 2.2. Serialisation is not written yet; that belongs to T2's file form.
- **The engine side.** The ramps (T3), the slots (T4), the player wiring (T5), the hand in the engine and the X1 (T6), and the recorder (T7) are all for later. The core gives them `LaneCursor::block`, `LaneHand::advance` and `output`, `thin_knob` and `thin_switch`, `replace_stretch` and `repin`.
- **Recorded-event harness.** The test helpers `play()` and the block loops in the tests are its first form. A file format for recorded event sequences is for T7.
