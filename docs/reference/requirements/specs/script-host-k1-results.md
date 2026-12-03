# V2-K1: the Luau script host prototype, results

This is the script runtime of V2-087, "scripts on the command list": one sandboxed Luau state per script, through mlua, as V2-087 decided and M6 confirmed.
- **Who and where:** DEV2, 14 Nov 2026, on the mini PC.
- **What it is:** a standalone Rust crate, `script_host`, using mlua 0.10.5 with Luau 0.663; about 890 lines with the tests.
- **Where it is:** outside the repo, in `C:\Claude\ArtCraft\v2-measure\k1-script-host\` (`src\lib.rs`, `src\thread.rs`, `src\tests.rs`, `SOURCES.txt`).
- **Tests:** 11, all passing.

## 1. What a script sees

| Global | What it does |
|---|---|
| `cmd.send(path, value, {at = ...})` | Sends a command. Only names in the manifest, with the right type (bool, number, trigger, text). `at` is `"now"`, `"next_beat"`, `"next_bar"` or a beat number: a **clock-stamped** command. The host only stamps it; the engine's scheduler places it (stage 1) |
| `state.get(path)` | Reads published state (the engine's last snapshot), by name. Any other name is an error |
| `settings.declare{...}` and `settings.get(name)` | A script declares its settings (name, bool/number/text, default, label, min, max). The host returns the schema for a **generated settings page**, and `get` gives the user's value, or the default if the value is unset or the wrong type |
| `log.info(...)`, `log.warn(...)` | The console, with the script's name (log-first debugging, as V2-087 says) |
| `components.Button{cmd, shift_cmd, value, at}`, `components.Pot{cmd, shift_cmd, scale, deadband}`, `components.set_shift` | A small Components-style mapping library with a shift layer, loaded into every state |
| Handlers it may define | `on_control(name, value)` for controller input by control name, `on_beat(deck, beat)`, `on_bar(deck, bar)`, `on_load(deck, title)`, `on_cue(deck, n)`, and `on_button(n)` for user buttons and macros. These are three of V2-087's four places; action cues are `on_cue` once a song's record carries them |

**There is nothing else.** No io, os.execute, require, loadfile or dofile, debug, string.dump or bytecode, and no other script's state. The host's own tables (`cmd`, `state`, `components`) are read-only, so a script cannot redefine `cmd.send`.

## 2. What the host guarantees

| Rule (V2-087) | How |
|---|---|
| One state per script | A fresh `Lua` for each script: Luau `sandbox(true)` after the host's globals are in |
| Time budget | A per-call deadline (2 ms by default; loading gets 25×) checked by Luau's interrupt. A runaway loop is stopped, and the host is held under 30 ms in the test with a 5 ms budget |
| Memory limit | `set_memory_limit` per state (4 MB by default). Over it, the script is stopped |
| Errors stop only the script | A runtime error, an unknown command or state name, a wrong type, the budget, the memory limit, or a panic in a host function: that script is marked `Stopped("…why…")` and gets no more events. The others run on |
| A failed call sends nothing | The commands a handler sent before it failed are dropped, so a half-done handler never leaves half its moves applied |
| Never on the audio thread | `ScriptThread`: the host and all states live on their own thread; events and state go in by channel, commands and log lines come out. mlua's states are not `Send`, which this design doesn't need |
| Panics | `panic = "unwind"` (M6's rule), and every handler call is wrapped in `catch_unwind` |
| Reload on save | `reload(name, source)` swaps in the new version only if it loads, keeping the settings. A broken save leaves the old version running and logs why. A stopped script comes back with a good reload |
| Tests from recorded controller input | `replay(host, recording)`: a text recording (`control play 1`, `bar a 4`, `load b <title>`, `cue b 8`, `button 1`, `state deck.a.bpm 128`) in, every command out, in order |

## 3. Tests

| Test | What it proves |
|---|---|
| `a_mapping_script_turns_recorded_input_into_commands` | An X1-style mapping (shift layer, play/sync, cue, filter pot with a dead band, loop at the next bar, two settings) turns a recording into exactly the expected 5 commands. A release sends nothing, the dead band holds, an unmapped control logs a warning, and changed settings apply at once |
| `event_scripts_get_beats_bars_loads_cues_and_buttons` | on_bar every fourth bar (at the next beat), on_beat at a beat number, on_load by title, on_cue 8 stops the deck, on_button |
| `scripts_read_only_published_state` | A state read drives a command; reading `system.password` stops the script |
| `only_published_commands_with_the_right_type` | An unknown command, a wrong type and a bad `at` each stop their script with the reason; a good script in the same dispatch still sends |
| `a_runaway_script_is_stopped_by_its_budget_and_the_others_run_on` | `while true do end` is stopped within the budget; its earlier command is dropped; the other script keeps working on later events |
| `a_script_over_its_memory_limit_is_stopped` | A script allocating past 2 MB is stopped as "out of memory"; the other runs |
| `a_panic_in_a_host_function_stops_only_that_script` | A Rust panic in a callback is caught; that script stops; the other runs |
| `the_sandbox_holds` | 11 probes, including replacing `cmd.send`, `state.get` and `components.Button`: all refused |
| `a_script_that_does_not_load_says_why_and_reload_keeps_the_old_one_on_error` | A syntax error or a bad setting type stops the script at load with the reason; a broken reload keeps the old version; a good reload replaces it and also brings back a stopped script |
| `the_host_runs_on_its_own_thread` | Add, events, status and stop through the channels: two commands, one log line, three calls counted |
| `eight_scripts_at_a_thousand_events_a_second_cost_little` | 1,000 controller events to 8 mapping scripts: 7.8 ms in all (7.8 µs an event, about 1 µs a handler), longest call 42–77 µs, 6,320 commands. That is under 1% of one core at 1,000 events a second, as M6 measured |

## 4. Findings for V2-087 and stage 1

1. **Put the host's API in before the sandbox closes.** Luau's `sandbox(true)` makes every global table read-only, which is what stops a script redefining `cmd.send`. So the order is: host globals, the mapping library, the sandbox, then the script.
2. **A failed handler must send nothing.** Dropping its buffered commands makes each call all-or-nothing. Without that, a script stopped by its budget mid-handler could leave, for example, a filter moved but its effect not switched. Proposal: write this into V2-087 as a rule.
3. **Panic messages still go to stderr.** `catch_unwind` holds the panic, but Rust's default panic hook prints it first. The host should install a hook that writes to the script console and the health log instead.
4. **Stage 1's manifest feeds the host directly.** The `Manifest` here (commands and state with types) is the subset of V2-089 that scripts need. Generating it from the registry gives the scripts' type hints too (V2-092).
5. **Events carry no time stamp yet.** Controller input arrives in order but unstamped. When stage 1's command envelope has stamps, `on_control` should get the stamp, so "at the next bar" is measured from the hand's moment, not the script's.
6. **The recording format is the test bench.** The plain-text `replay` lines are short enough to write by hand, and a controller recorder can produce them. Proposal: the same format for V2-087's "tests from recorded controller input".
7. **One thread for all scripts is enough.** At about 1 µs a handler, 8 mapping scripts at 1,000 events a second use under 1% of a core. Groups of scripts on separate threads are only needed if one script group must be isolated from another's budget stalls.

## 5. Not built here

- **The fourth place:** action cues in a song's record. `on_cue` is ready for them.
- **Script packages and the badge rule** (sharing), the console screen, the settings page itself (the schema is ready), and the Mixxx, TSI and VirtualDJ mapping imports.
- **The engine side:** the scheduler that places `next_bar` commands, and real state snapshots (stage 1).
