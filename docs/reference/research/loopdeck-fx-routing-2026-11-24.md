# Loop Deck FX1 / FX2: how the engine would do it (24 Nov 2026)

Read-only. Code read at `origin/v1.1-loopdeck-sync` 67954de2: `engine.rs` (the mixer loop around `render_loop_decks`), `fx.rs` (`FxUnit`,
`FxRouting`, `begin_block`, `process`), `rt.rs` (effect instances), `ui_main.rs` (assign buttons), `ui_controller.rs`, `x1.rs`.
Request (user, 24 Nov): "add FX1 and FX2 for the whole loop deck, with option to add fx1/fx2 to each loop individually." Updated the same day for the user's rule: the per-loop flags are the truth and the deck buttons are set-all plus an indicator. Sections 2 to 7 replace the first version, which assumed a deck-level assignment and an OR rule.

## 1. How a normal deck gets FX unit 1 and 2 today, and whether a Loop Deck already does

- **Assignment**: each deck has `fx[u]` (bool per unit). Buttons: the "FX" row of the deck's mixer channel strip, 2 boxes (4 with 4 units)
  (`ui_main.rs`, "FX Unit assign buttons"). X1: the two ASSIGN buttons of each half (`Button::Assign(side, 0|1)`, job `FxAssign`). MIDI: `Ctl::FxUnitOn(n)`.
  All set `deck.fx[n]`.
- **Engine**: an insert chain on the channel. Per block, `engine.rs` builds `ins[u][i]` and `post[u][i]` from `decks[i].fx[u] && decks[i].sounds()` and the
  unit's routing: **Insert** (default) runs the unit right after the channel EQ and before the channel filter, units chained 1 > 2 > 3 > 4;
  **Post Fader** runs it after the fader (External mixing: before the limiter), so it is still heard with the fader down; **Send** is disabled
  (never chosen). Not a send bus: the unit's own Dry/Wet knob does the mixing.
- **Instances**: an FX unit keeps one running effect instance per channel (`procs[unit][deck][slot]`), so two decks on the same unit do not share
  delay lines. The instances are created off the audio thread (`rt.rs`, `Cmd::FxProc`) when `fx[u]` goes on. `begin_block` only starts them.
- **A Loop Deck**: it is a channel like any other. `sounds()` is true for a Loop Deck, the idle skip excludes it (`!d.loopdeck`), and its summed
  output `deck_buf[i]` goes through the same EQ, FX, filter, fader path. So **the deck-level FX1/FX2 of a Loop Deck already work**: the
  assign boxes in its channel strip and the X1/MIDI controls set `fx[u]` on it, and the sum of all eight loops is processed. I read it, I did not
  hear it. The Loop Deck panel does not show those buttons (the user's 23 Nov panel list kept only loops, SYNC, MASTER).

## 2. The rule now (user, 24 Nov): the per-loop flags are the truth

Each row has `fx[0]` and `fx[1]`. The deck's FX1 and FX2 buttons are a **set-all control and an indicator derived from the rows**:
off when no loaded loop has the unit, partial ("FX1 2/5", outlined) when some do, fully on when all loaded loops do. Press when off or partial: all
loaded loops on. Press when all on: all off (the second press is Strategy's assumption, to be confirmed). Empty rows do not count; "loaded" means
state Ready (a row that is Armed or Recording has no sound of its own yet). Strategy's OR rule is replaced and its gate is gone.

**What follows for the engine**: per-loop routing is the base case, not an add-on, and the deck-level assignment must no longer process a Loop Deck. In
`engine.rs` the masks `ins[u][i]` and `post[u][i]` take `decks[i].fx[u] && sounds()`: for a Loop Deck channel that term is dropped (the `loopdeck` flag
exists on the deck). The field `decks[d].fx[u]` stays but a Loop Deck ignores it, so nothing is processed twice. A deck that was assigned in its strip and
is then switched to Loop Deck would go silent on that FX; the switch-on can translate it into set-all once.

## 3. Per-loop routing: the smallest design (the former "option A" is now the only one)

The engine cannot send a lane to a unit as it is: a unit has one instance per channel and takes a whole channel signal, and `LoopDeck::tick` returns one sum.

- **Groups.** `LoopDeck::tick` sums the lanes into four fixed buses by their flags: dry, FX1 only, FX2 only, both. FX1 only goes through unit 1's instance for that bus;
  FX2 only through unit 2's; "both" through unit 1 then unit 2 (chained 1 > 2 as on a deck) with its own two instances. The four are added to give the deck's sum,
  which continues into the channel strip (EQ, filter, fader) with no deck-level FX. Why not two buses only: a lane on both units cannot be taken out of an
  FX1 bus after the sum, and one instance holds one signal's delay lines.
- **Instances.** At most four per Loop Deck; one exists only while a lane uses that combination. The usual case is cheap: after a set-all every loaded
  lane has the same flags, so there is one group, which costs what a normal deck on that unit(s) costs today (one instance for FX1, two for FX1+FX2). The
  worst case is a mix of all three combinations. Instances are made off the audio thread by the UI (`Cmd::FxProc`, as `rt.rs` does for decks). The per-channel tables
  (`NCH` = 4, `procs`, `xa`, `xmode`, `prev_active`) grow by the bus channels (4 + 4 decks x 3 = 16 channel slots, or fewer if the number of Loop Decks is limited).
- **Where it runs**: in `render_loop_decks` (the block's `clk` is there; the `fx` units are added to its arguments), before the deck's EQ and fader, as an insert.
- **0 allocations on the audio thread**: yes. The bus sums are fixed arrays, instances come from the UI thread, the lane flags are two bools.
- **Latency**: none added (the effects have no look-ahead; the buses join in the same frame). Tails continue while the bus has an instance.
- **CPU**: not measured. Typical (set-all) = a deck on FX today. Worst = four decks' worth of FX for one Loop Deck. HV-156's 2x8 bench (16 loops at 3.6 % of the
  period) had no FX, so a bench with FX1 + FX2 as set-all and as a mix is part of the job. An off unit costs nothing: unused buses are not run.
- **Not recommended**: per-lane instances (eight per unit per Loop Deck, always): simpler to write, 2 to 8 times the CPU.
- **Routing preference**: the unit's routing (Insert / Post Fader) cannot apply to a lane, which has no fader of its own before the deck's. A Loop Deck's FX run as Insert
  whatever the unit is set to, and the tip says so. Keeping a Post Fader unit post-fader would need the four bus sums kept separate through the strip: more CPU, not proposed.

## 4. What the flags do at the edges

- **A new loop (recorded or loaded into an EMPTY row)**: inherits on if the deck button is fully on at that moment (every loaded loop has the unit), else off
  (Strategy's suggestion). With no loop loaded the indicator is off, so the first loop gets off. The flag is set when Record is pressed or the load is picked, so it is in place before the loop plays.
  Fully on stays true when the user deletes a loop (the rest still all have it), and the next recording in that row gets on again.
- **A new loop swapped into a PLAYING row** (the next-bar swap): the row keeps its flags. They belong to the row, as level and mute do.
- **Deleting a loop**: the row's flags reset (the row is empty and does not count).
- **Set-all** writes the flag of every loaded row in one operation (`LaneOp::FxAll { unit, on }`, applied in one block), so no half-set state is heard.
  A single row is `LaneOp::Fx { unit, on }`.

## 5. X1 and MIDI

- The two ASSIGN buttons of a half (`Button::Assign(side, 0|1)`, job `FxAssign(i)`) go through `Ctl::FxUnitOn(n)`, which reads `decks[d].fx[n]` for the LED and the toggle and writes it.
  For a Loop Deck half the read returns "fully on" (true only when every loaded loop has the unit), and the write becomes set-all(new). The toggle then does what the user
  set: off or partial gives all on, all on gives all off. MIDI controllers mapped to `FxUnitOn` get the same.
- LED: partial can use the dim or blinking state the Loop Deck's row LEDs already use, so partial is visible on the unit.
- The strip's FX boxes for a Loop Deck draw the derived state (off, "n/m", on) and a click is the same set-all.
- Per-loop FX stays on the screen: the eight bottom buttons are the loops in every layer. FX ON and the FX knobs act on the unit itself and apply as to any deck.

## 6. Where the flags live, and whether a saved loop keeps them

- **Live state**: in the `Lane` struct next to `level` and `mute` (`loopdeck.rs`, not in `LoopRec`, which is the loop's audio and its editing). The screen keeps its
  own copy (as it does for mute) and pushes `LaneOp::Fx` / `FxAll`; the audio thread has the flags the engine reads. Two bools per row, fixed size.
- **The loop store manifest: recommend NO.** FX is a mixing setting of a row, like level and mute, which the store does not keep. The store keeps edits that change the loop
  itself (trims). A loop loaded into another row, deck or session should come in dry or by the inherit rule, not carry an effect chosen for a different mix. The place to keep row settings
  (FX flags, level, mute) is the session file of the SooperLooper spec pass (idea 12), not the loop folders. If the user wants the opposite, it is two optional manifest fields written
  like the trims were.
- **The effect itself** (which effect FX1 is, its knobs) stays in the unit, shared by all decks, as today.

## 7. Size and risks

- **Size: M to L.** Engine: bus sums, instance table growth, instance creation, masks for Loop Decks (M). Lane flags, ops, set-all and the inherit rule (S to M). Deck button
  with the partial look, strip boxes, X1 LED and controller change (M). A CPU bench and a click/tail test (S). The four layouts add the per-loop buttons.
- **Risks**: (1) CPU of mixed groups, unmeasured. (2) Every array indexed by channel changes size (`NCH`, `procs[u][d][s]`, `xa`, `xmode`, `prev_active`, the instance table in `rt.rs`),
  and the `fx.rs` tests must pass at the larger `NCH`. (3) Dropping the deck-level assignment for a Loop Deck is a behaviour change for anyone who used the strip box on one; the translation
  at switch-on covers it. (4) A Loop Deck's FX sit before its EQ and fader; ordinary decks' FX sit after the EQ: a small difference in sound, not in design. (5) Tails: a bus left unused is
  silenced and its instance released so a stale tail never comes back; a deleted loop's tail on a bus plays out. (6) A unit's effect change (`kinds`) must rebuild bus instances as
  it does for deck ones (`rebuild`). (7) A Post Fader unit applies to a Loop Deck as Insert (stated above). (8) The second press (all on gives all off) is Strategy's assumption, to be confirmed.
- **Order**: lane flags, ops, set-all and the derived indicator first (no sound change yet); then the buses behind the CPU bench; then the X1 mapping.

## 8. The user's answers (24 Nov, via Strategy): settled, and what they change here

- Three looks of the deck FX button: OFF (no loaded loop has the unit), PARTIAL (outlined, with a count such as "FX1 2/5"), fully ON (all loaded loops). This is section 2 as written.
- Presses: from off or partial a press turns the unit on for ALL loaded loops; when all are on, a press turns it off for all; the next press turns it on for all again. Same for FX2.
  Per-loop buttons stay the single-loop control. Empty rows do not count. **Risk 8 (the second press) is closed**: it is the user's rule, not an assumption.
- "On for the Loop Deck and all loops": there is no separate deck-level flag in the design (the deck state is derived from the rows), so set-all is the whole of it. A loop recorded
  or loaded into an empty row afterwards follows the inherit rule in section 4 (on only if the button is fully on).
- Size before any build, unchanged: **M to L** (engine buses M, lane flags and set-all S to M, button looks and X1 M, bench S). The first step with no sound change (flags, ops,
  set-all, the derived look) is S to M on its own. Nothing is built.
