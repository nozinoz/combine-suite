# SooperLooper source study for the Loop Deck (24 Nov 2026)

Read-only study. The code was only read. Nothing was built, run or installed.

## 0. Source and scope

- Repository: github.com/essej/sooperlooper (official). Shallow clone.
- Clone path: C:\HvCapture\research\sooperlooper-src
- Commit studied: c5e22ce76ae9a6b358fe7d85720c61dfc5af8bec ("updated web page for 1.7.9", 2023-07-30).
- Declared licence: GNU General Public License. File COPYING is "GNU GENERAL PUBLIC LICENSE Version 2, June 1991". The source headers (for example src/plugin.cc:1-18) say version 2 or, at the user's option, any later version. README.md:28 says the software is licensed under the GPL. Nothing more is stated here.
- Nothing in the repository was addressed to an AI. No instructions were found.
- File names differ from the brief. The loop state machine is in `src/plugin.cc` (not plugin.cpp). It is a LADSPA plugin, one instance per audio channel of a loop. `src/looper.cpp` wraps it. `src/engine.cpp` owns the sync sources and the loop list.
- Line numbers below are from this commit. Those I looked up exactly are right. Some ranges are approximate (give or take about 15 lines), mainly where I cite a block of per-sample code in plugin.cc (lines 3200-4500) and in the sync and fade notes.

How the pieces fit:

- Engine (engine.cpp) holds N loops, the global tempo, the sync source and the selected loop.
- Each Looper (looper.cpp) holds one plugin instance per channel and a table of control "ports" (looper.cpp:190-260).
- The plugin (plugin.cc) is the real loop engine. It is driven by a "Multi" control value that names a command (plugin.cc:1806-1830, 1985 onward).
- Sync is passed between loops as a per-sample float buffer. 0 = nothing, 1 = a sync point, 2 = a cycle boundary (engine.cpp:2361-2415, plugin.cc:4350-4380).

## a. Loop commands and modes

Command names are mapped in src/command_map.cpp:41-80. Plugin code is in plugin.cc. State numbers are in plugin.hpp:89-110 and plugin.cc:83-103.

| Command | What it does and how it ends | Where |
|---|---|---|
| record | From empty: waits for the threshold (if set), then records. A second press ends it and the loop plays. The length becomes the loop and the first cycle. | plugin.cc:1985-2093, 3229-3300, 3317 |
| overdub | Adds input on top of the playing loop. Each pass keeps `feedback` of the old loop. Never changes length. A second press goes back to play. | plugin.cc:2095-2195, 3549-3700 |
| multiply | Repeats the loop under you and adds input. Length grows by whole cycles. Ends on the next cycle edge in round mode, or at the press when not rounded. | plugin.cc:938, 1124, 2196-2293, 3753 |
| insert | Inserts new audio at the press point. It always adds exactly one cycle of length. | plugin.cc:1192, 1308, 2294-2374, 4016 |
| replace | Replaces loop audio for the duration. The old audio is not heard during it. | plugin.cc:1494, 2375-2453 |
| substitute | Like replace, but you still hear the old audio while recording. On the next pass only the new audio plays. | plugin.cc:1479, 2454-2529 |
| reverse | Flips the play direction. If quantize is on, it waits for the next boundary. Ending record with reverse plays the loop backwards once, then mutes (doc_commands.html). | plugin.cc:3002-3046 |
| mute / mute_on / mute_off | Silences loop output. Dry audio still passes. Pressing again resumes in time (continuous), or can wait for a sync point if `mute_quantized` is on. | plugin.cc:2530-2664 |
| pause / pause_on / pause_off | Stops playback and remembers the position. Un-pause continues from that position. | plugin.cc:2530-2664, 1545-1560 |
| trigger | Restarts the loop from its beginning (the stored sync position). If sync is on, it waits for the next sync point. Ends a multiply or insert first. | plugin.cc:3110-3160, 1587-1622 |
| oneshot (once) | Like trigger, but at the end of the loop it goes to mute by itself. | plugin.cc:3047-3109, 1623-1660, 4466-4470 |
| mute_trigger | If not muted, mute. If muted, trigger. | plugin.cc:1855-1862 |
| undo / redo | See section d. Undo while a command is still waiting for sync cancels that waiting command. | plugin.cc:2808-2880, 2946-3001 |
| undo_all / redo_all | Walk the whole history back or forward. A long press of undo or redo turns into these. | plugin.cc:2881-2945, looper.cpp:896-903 |
| scratch | Playback rate follows changes in the "scratch position" control. The author calls the implementation rough. | plugin.cc:2732-2807; doc_commands.html |
| delay (tap delay) | Tap twice to set a delay time. The loop becomes a delay line with feedback. Replace toggles hold, reverse works. Any other command leaves delay mode. | plugin.cc:2665-2731, 4611 |
| solo / solo_next / solo_prev | Mutes all other loops. Toggles. Only one solo at a time. | engine.cpp:1023-1100, looper.cpp:466-500 |
| record_or_overdub | One button: record if empty or recording, overdub otherwise. A second tap within 0.5 s becomes "undo twice". A long press becomes undo_all. | plugin.cc:1863-1873, looper.cpp:820-850, 896-905 |
| record_exclusive, record_or_overdub_excl, *_solo, *_solo_trig | The same one-button record, plus "finish whatever the other loops are doing" or "solo this loop". | engine.cpp:1023-1100 |
| set_sync_pos / reset_sync_pos | Mark the current position as the loop's sync start, or clear it. Trigger then returns to that mark. | plugin.cc:3160-3175 |
| load / save loop | Audio file to loop, loop to audio file. See section g. | looper.cpp:1493, 1677 |

Notes:

- Replace and substitute are built on the overdub start routine, then switched to their state (plugin.cc:1479-1508). So each one makes a new undo step.
- The one-button commands exist because the author used a foot pedal. Their long-press and double-tap rules are in looper.cpp:807-912.
- The docs list "OVERDUB is never quantized" (doc_sync.html). The code has an `overdub_quantized` switch (plugin.cc:2097-2112), off by default (looper.cpp:211-225 does not set it). The start of an overdub is not waited on. The end of an overdub waits only if `overdub_quantized` is on. This is my reading, partly verified.

## b. Loop and cycle model

- A cycle is the length of the first recording. It is stored as `lCycleLength`. The loop length is `lCycles * lCycleLength` (plugin.hpp:122-170, plugin.cc:1156).
- After the first record: loop length equals cycle length, cycles = 1 (plugin.cc:3481-3484).
- Multiply: starts a new chunk with cycles = 1 and adds one cycle each time the playhead passes a cycle edge (plugin.cc:1018, 3985). The loop becomes N cycles long. The cycle length stays the same.
- Multiply on a multi-cycle loop can shrink it. The doc says "You can actually make an already multiplied loop have fewer cycles" (doc_commands.html). The code has a zero-length guard in endMultiply (plugin.cc:1132-1140).
- Multi-increase: while ending a multiply, more presses add more cycles ahead of time (plugin.cc:946-960, 2209-2230, 3967).
- Insert: new chunk has loop length + one cycle (plugin.cc:1196-1200). The cycles count goes up by one (plugin.cc:1244).
- Ending multiply or insert with record, while not quantized, ends at once and resets the cycle length to the whole loop, cycles = 1 (plugin.cc:2019-2075). That is the only way the cycle length changes after the first record.
- Round mode (`round`): a multiply/insert end waits for the end of the current cycle, and keeps recording until then. Without round it ends at the press and the length is a whole number of cycles anyway (plugin.cc:1143-1190, 3933).
- Feedback: the old loop is scaled by `feedback` once per pass while overdubbing, multiplying or in delay (plugin.cc:3672-3694, 3926-3953). `use_safety_feedback` (default on) multiplies by 0.96 even at 100% feedback, to stop clipping (plugin.cc:76, 1783, 3672). "Use feedback while playing" scales the loop in play state too (plugin.cc:4490-4492), default off (command_map.cpp:95).

## c. Sync and quantize

Sync sources (engine.cpp:2140-2165, global `sync_source`):

- -3 internal tempo, -2 MIDI clock, -1 JACK transport, 0 none, N greater than 0 = loop N (1-indexed). Source list from doc_osc.html; code uses the enum in engine.hpp (not fully read).
- Internal tempo: the engine counts samples and writes a sync buffer. A "2" is written once per quantize interval (engine.cpp:2395-2410).
- When a loop is the source, the tempo is derived from that loop's cycle length and `eighth_per_cycle` (engine.cpp:2610-2640). The source loop is run first in each audio block so followers see its sync buffer (engine.cpp:855-870, 913-920, 934-945).

Quantize (per loop `quantize`, plugin.hpp:83-87): 0 off, 1 cycle, 2 8th, 3 loop.

- Interval in samples: eighth = sampleRate x 30 / tempo. Cycle and loop quantize use eighth x eighthPerCycle / 2. 8th quantize uses half of that again (plugin.cc:1787-1795; the same in transitionToNext, 1520-1527).
- With no sync source, a loop makes its own sync marks when its playhead crosses a cycle, loop or eighth boundary (plugin.cc:4388-4395 region: `lCurrPos + lSyncPos` modulo cycle, loop or eighth length).

How a quantised action is scheduled (this is the key fact):

1. The command arrives. If sync and quantize are off, it acts at once (for example plugin.cc:2132-2160).
2. Otherwise the plugin sets `nextState = X` and `waitingForSync = 1` and goes on playing (for example plugin.cc:2287-2290 for multiply).
3. In the play loop, every sample checks: waiting, and the sync input is non-zero (or, with no sync source, the loop's own boundary is hit). Then it calls `transitionToNext` at that exact sample (plugin.cc:4410-4425).
4. So the action starts on the precise sample. The block is not cut. Events from outside are also placed at a sample offset inside the audio block (engine.cpp:815-850).
5. Undo while waiting cancels the pending action (plugin.cc:2830-2835).

Other sync controls:

- `sync` per loop: the loop follows the sync source. The slave port value is 1, or 2 if relative sync is on (looper.cpp:219, 1106-1114).
- Relative sync (`relative_sync`, mode 2): record may start at any moment. The plugin remembers the sample offset from the last sync point, `lSyncOffset` and `lSyncPos`, and rounds the end to a multiple of the interval. Trigger later returns to that offset (plugin.cc:3267-3290, 1587-1650). doc_sync.html describes it as like the EDP's unquantized SyncRecord.
- `round_integer_tempo`: when recording ends, the length is stretched or cut so the tempo is a whole BPM. It folds the tempo into 60-240 by doubling or halving eighths (plugin.cc:3413-3440). Default off.
- `playback_sync`: when the loop is near a boundary and a sync point arrives, the playhead is re-set to the matching position, within one quantize interval. It does not stretch audio (plugin.cc:4394-4410; doc_sync.html says so). Useful against MIDI-clock drift.
- `sync_offset_samples` (port `SyncOffsetSamples`) shifts where a trigger lands (plugin.cc:4400-4405, 3055-3063).
- `eighth_per_cycle`: how many eighth notes make a cycle. Default 8, global (engine.cpp:2195-2210).
- `smart_eighths` (default on): if tempo goes over 240 or under 60, halve or double eighths per cycle (engine.cpp:2176-2195).
- Latency compensation: input, output and trigger latency in samples, used to place overdubs and to cut the start of a record (plugin.cc:1010-1012, 3480-3495; doc_sync.html).
- The rate of loop playback can change quantized: a rate change waits for a sync mark (plugin.cc:4388-4392, 4478-4500).

## d. Undo and redo

- Every loop (per channel) has its own history: a doubly linked list of `LoopChunk` records, `headLoopChunk` to `tailLoopChunk` (plugin.cc:361-460, plugin.hpp:122-170).
- Every destructive command (overdub, multiply, insert, replace, substitute, delay) calls `pushNewLoopChunk`, so each is one undo step. The new chunk is written to the next free memory in a ring buffer (plugin.cc:310-395).
- Memory is a ring. The buffer size is the next power of two above sampleRate x seconds (plugin.cc:495-525). The default loop time is 40 s (sooperlooper.cpp:62); looper.cpp sets the environment variable that the plugin reads. plugin.cc:61-63 has an 80 s fallback. At 48 kHz, 40 s gives 2,097,152 samples (about 43.7 s) per channel, as 32-bit floats.
- When new audio would overwrite the area of old chunks, `invalidateTails` marks the oldest chunks invalid and moves the tail forward (plugin.cc:259-306). So the oldest undo levels are lost first. There is no fixed number of levels.
- Undo: pops the head. The playhead position is carried to the previous chunk (plugin.cc:425-447). Redo: moves forward if there is a "next" and no new operation was done since (plugin.cc:448 onward; doc_commands.html).
- Undo is cross-faded. State `UNDO` plays the old and new chunk together while the fade runs (plugin.cc:2850-2870, 4310-4335, 4460-4465).
- Undo all can be redone: the tail is kept (plugin.cc:397-422).
- If the loop only has the first recording, undo goes to "off" (UNDO_ALL state) with a fade out (plugin.cc:2845-2860).
- Memory shown to the user: "free" and "total" seconds as output controls (doc parameters.html items 17-18; command_map.cpp:132-133).

## e. Per-loop parameters

From command_map.cpp:92-132 (name, range, default) unless noted.

| Parameter | Range / default | Meaning |
|---|---|---|
| rec_thresh | 0-1, 0 | Input level that starts record. Ignored when finishing. |
| feedback | 0-1, 1 | Share of old loop kept per pass. |
| use_feedback_play | on/off, off | Apply feedback also while playing. |
| use_safety_feedback | on/off, on | 0.96 cap on feedback (plugin.cc:76). |
| dry / wet | 0-1; 0 / 1 | Input monitor level and loop output level. Smoothed per sample. |
| input_gain | 0-1, 1 | Input level into the loop only. |
| rate | 0.25-4, 1 | Playback and record rate. Done with libsamplerate, plus Rubber Band stretch options (looper.cpp:39, 61-62, 172-176). |
| use_rate, scratch_pos | | Scratch controls. |
| quantize | 0 off, 1 cycle, 2 8th, 3 loop | When commands start and stop. |
| round | on/off | Ending multiply/insert waits for cycle end. |
| sync, relative_sync, playback_sync | on/off | See section c. |
| mute_quantized, overdub_quantized, replace_quantized | on/off | Make mute/un-mute, overdub end and replace end wait for sync. `replace_quantized` is read as a local flag that starts true in the run function (plugin.cc, near line 1770) and can be set through `sl_set_replace_quantized` (plugin.cc:224). I did not trace who sets it. |
| fade_samples (xfade) | 0-4096, 64 | Length of the fades. See section h. |
| input_latency, output_latency, trigger_latency | 0-32768 samples, 0 | Compensation. |
| pan_1..pan_4 | 0-1, 0.5 | Pan per channel to the common outputs. |
| use_common_ins / use_common_outs | on/off, on | Use the shared stereo ports. |
| stretch_ratio, pitch_shift, tempo_stretch | 0.5-4, +-12 semitones | Rubber Band based. I did not read the details. |
| round_integer_tempo | on/off | See section c. |

Global: tempo (default 120), eighth_per_cycle, sync_source, tap_tempo, selected_loop_num, smart_eighths, use_midi_start / use_midi_stop, output_midi_clock, common dry/wet/input gain (command_map.cpp:160-190).

Output values the UI reads: state, next_state, waiting, loop_len, loop_pos, cycle_len, free_time, total_time, peak meters, is_soloed (command_map.cpp:124-140).

## f. Control surface

Commands have four event types (command_map.cpp:30-38; event.hpp):

- `down`: a press. `up`: a release. `upforce`: a forced release for hold-style (SUS) action. `hit`: one single press with no release.
- `set`: set a control value. `get`: ask for a value. `g_set`: set a global.

How release is treated (looper.cpp:807-912):

- On `down` the loop stores the time of the press. The command starts at once.
- On `up`: it is ignored if the loop is in plain play and the command is not reverse, delay, undo or redo. Otherwise it only counts if the press lasted over 1 second (the "SUS" rule). Then the release repeats the command, which ends the operation.
- So a quick tap is a toggle. A hold longer than 1 s is a momentary action.
- Long-press undo or redo becomes undo_all or redo_all. Long-press of the one-button record becomes undo_all.
- `upforce` skips the time test, and turns multiply/insert into record to end unrounded when quantize is off (looper.cpp:866-880).
- Double-tap (under 0.5 s) on record_or_overdub becomes undo twice (looper.cpp:820-850).

Addressing (doc_osc.html; engine.cpp:860-890, 1032, 1484):

- OSC path `/sl/#/down s:cmd`. `#` is the loop index from 0. `-1` means all loops. `-3` means the selected loop.
- The selected loop is set by `selected_loop_num`, `select_next_loop`, `select_prev_loop`, `select_all_loops`, and by solo or record-exclusive commands.
- `/sl/#/set s:control f:value`, `/sl/#/get`, `/sl/#/load_loop`, `/sl/#/save_loop`. Global: `/set`, `/get`, `/save_session`, `/load_session`.

MIDI bindings (midi_bind.hpp, midi_bridge.cpp:440-640):

- A binding is: channel, type (note on `on`, note off `off`, `cc`, `pc`, `ccon`, `ccoff`), command or control, loop index, value bounds, data range, style (normal, gain, toggle, integer).
- Lookup key is (status byte << 8) | parameter, so one MIDI message can feed several bindings.
- Command `note`: value over 0 sends `down`, else `up`. `susnote`: value over 0 sends `down`, else `upforce`. `down`, `up` and `set` can be bound directly.
- Toggle style flips between the two bounds on every press, using stored state per binding (midi_bridge.cpp:511-519).
- Binding files are plain text (.slb, for example src/oxy8.slb): `channel type value command control instance [min max style]`.
- MIDI Start/Stop/Clock can drive sync (midi_bridge.cpp:560-575, engine.cpp:1378-1415).
- Mapping 8 buttons: eight bindings, each with its own loop index (0-7), or one set of bindings with instance `-3` and a selected-loop number. "Hit" is the toggle-by-press way. "Down/up" gives hold behaviour.

## g. Session and loop files

- Session: one XML file, root `SLSession`, with a `Globals` node (tempo, eighth_per_cycle, common dry/wet, input_gain, sync_source, latency and MIDI flags) and a `Loopers` node (engine.cpp:2915-3000).
- Each `Looper` node holds: index, name, channels, loop_secs, discrete_io, common in/out flags, relative_sync, auto_latency, stretch values, a panner node, and a `Controls` list of every control name and value (looper.cpp:1805-1870).
- Audio is optional. When saved with audio, each loop is written as `<sessionfile>_loop_NN.wav` and the node gets a `loop_audio` property (engine.cpp:2970-2985).
- Loop audio file: WAV, 32-bit float by default, or 16-bit PCM as a second option (looper.cpp:1705-1720). OSC docs say format and endian are currently ignored (doc_osc.html).
- Save writes the current head chunk only, not the undo history (read of looper.cpp:1677-1760; the play is not interrupted). I did not read the write loop to the end.
- Load: the file is pushed through the record path with sync, fades, quantize and latency forced off, then ended with record (or mute/pause as before). The result is a loop whose first cycle is the whole file. No sample-rate conversion (looper.cpp:1540-1660; doc_commands.html).
- Loading fails if the file is longer than the loop memory (doc_commands.html).

## h. Click avoidance

- One setting: `fade_samples`, default 64 (looper.cpp:211; command_map.cpp:106), range 0-4096 (GUI allows up to 128000, gui/main_panel.cpp:308). The plugin clamps it to at least 1 (plugin.cc:1761-1762). The #define of 128 (plugin.cc:65) is only the starting value before the control is read.
- At 48 kHz, 64 samples is about 1.3 ms. At 44.1 kHz, about 1.45 ms.
- The fades are linear ramps with a per-sample step of 1 / xfadeSamples (for example plugin.cc:1530-1545). They are not equal-power.
- There are five independent gain ramps per loop: output of the new loop, output of the playing loop, feedback of the old loop, and two for the source loop and feedback source while recording (plugin.cc:4452-4458, 3640-3650). They are stepped every sample.
- Each state change sets deltas for these ramps. Examples: to play, the old audio fades out and the play level fades in (plugin.cc:1530-1545). To mute, play fades out (1547-1560). Undo and redo cross-fade between two chunks (4310-4335, 4460-4465). Record start fades the input in (plugin.cc:3297-3302). Record end, in play, ramps (plugin.cc:1990-1995).
- The fade is at the operation edges (punch in and out), not at the loop wrap point. The playhead just wraps (plugin.cc:4503-4540). Seams are clean only if the recorded material is.
- Load runs with fades set to 0 so the file is copied as it is (looper.cpp:1558).
- Wet and dry levels, feedback and scratch position are also smoothed per block by linear steps (plugin.cc:1895-1925).

## Ideas for the Harvesta Loop Deck

This list is neutral. It names ideas, with no keep or cut verdicts. Sizes are rough (S, M, L). The Loop Deck already has: 8 rows, master-clock lock, next-bar load with an 8 ms equal-power crossfade, on-beat start (unshifted) and instant start (SHIFT), per-row undo, per-row delete, a deck loop length, and loops that may start on any bar of the cycle.

1. Undo history deeper than one step, per row (undo_all, redo, redo_all). Problem: a wrong overdub can be backed out step by step, and a redo gets the take back. Needs a stack of row versions in memory and a redo pointer. M. Unsure how much memory the deck allows.
2. Long-press on the undo button gives undo all. Problem: one button clears a row's whole history without a menu. Needs hold-time detection on the X1 button. S.
3. Quantised pending state with cancel. Problem: a command waits for the next bar, and undo cancels it before it fires. Needs a "pending" flag per row and one cancel path. S. The deck's next-bar load may already have it.
4. Overdub on a row (add new input on top of a loop), with a feedback amount. Problem: build up a loop in layers. Needs input routing into the row, a mix at record time, and a new undo step per pass. L.
5. Feedback level and a 0.96 safety cap. Problem: fade a loop out gradually while layering, and stop clipping at 100%. Needs one gain per row on the overdub path. S, but only with idea 4.
6. Multiply, insert and replace. Problem: lengthen or fix a part of a loop without re-recording. Needs cycle logic and edge rounding. L. Unsure that DJs would use them; they are the core of SooperLooper.
7. Cycle and loop-length model: the first recording sets the cycle, and the loop length is a whole number of cycles. Problem: loops longer than the deck length and still in grid. Needs a cycle length per row beside the deck length. M. The deck's "start on any bar of the cycle" idea is close to this.
8. Trigger back to a stored sync position. Problem: a loop recorded off the bar still restarts in time. Needs a stored offset per row (SooperLooper's `lSyncPos`). M.
9. Relative sync record: start recording at any moment, then round the end to the grid. Problem: do not wait for the next bar to begin; the loop still comes out whole bars. Needs offset memory and rounding at the end (rel sync, plugin.cc:3267-3290). M.
10. Round integer tempo on a recorded loop. Problem: a loop recorded to a deck whose tempo is not a whole BPM. Needs a length trim to a whole BPM and a fold into 60-240. S. Unsure whether this fits a deck locked to a master clock.
11. Playback sync: re-set the playhead to the grid when drift appears near a boundary. Problem: loops on a clock that drifts, such as an external MIDI clock. Needs a drift test at each sync mark. M. Not needed while the clock is internal.
12. One-shot play (play once, then mute). Problem: a vocal or fill hit fires once and goes quiet. Needs a one-shot flag and the end-of-loop fade. S.
13. Mute and un-mute that wait for the grid (`mute_quantized`). Problem: stop or start a row only on the beat. Needs a quantised mute with a pending state. S. The deck may already do this via next-bar.
14. Solo and record-exclusive: soloing one row mutes the others and restores the earlier mutes. Problem: audition a loop. Needs a saved mute state per row. S.
15. One-button record, then overdub, then play ("record or overdub"), with double-tap for undo-twice. Problem: eight X1 buttons only; one button per row for the whole cycle of use. Needs a per-row state machine and timing rules (0.5 s double-tap, 1 s hold). M.
16. Selected-row addressing (`-3`): a few buttons act on the selected row. Problem: a controller with few buttons. Needs a selected-row indicator on the deck. S.
17. Down, up and hit message types, with a hold of over 1 s acting as momentary. Problem: tap toggles, hold is momentary, on the same X1 button. Needs a press-time clock. S.
18. Per-row reverse, quantised. Problem: a flip lands on the beat. Needs a play direction and a pending flag. M. Reverse may need a read-backward path and a wrap fix at the loop edge.
19. Rate change per row, quantised to the next boundary. Problem: half and double speed without losing the grid. Needs resampling or stretching. L. Unsure; I did not read the rate path in full.
20. Record threshold: wait for the first sound before recording starts. Problem: a clean start on a vocal or instrument. Needs an input level test. S. Less useful when the deck records clock audio.
21. Fade length as one setting, with a low default (64 samples). Problem: no clicks at punch in and out. The deck already has an 8 ms equal-power crossfade, which is longer and smoother. S. SooperLooper uses linear ramps. The point to note is that it keeps the setting global and user-editable (0-4096 samples).
22. Memory counter: free and total seconds of loop memory shown to the user. Problem: the user can see how much undo is left. Needs a ring buffer or a count of stored versions. S.
23. Loop to file and file to loop as WAV (32-bit float), no sample rate conversion on load. Problem: save a good loop to the store, and bring a store loop back into a row. Needs a sample-rate check and a length check. S for the file, M for the store link. The deck already has a store of saved loops.
24. Session file as XML with a controls list per loop, and loop audio written next to it. Problem: save and recall a whole deck state, including the per-row settings. Needs a stable name list for every control. M.
25. Latency compensation (input, output, trigger) in samples. Problem: overdubs land on the grid when monitoring is outside the software. Needs a measured value per interface. M. Unsure how much it matters for loops started from the deck's own audio.
26. Smart eighths: fold the cycle length when tempo goes under 60 or over 240. Problem: a loop stays musical when the tempo is far from normal. Needs a fold rule. S.

Where I am unsure:

- Which parts of the quantise logic depend on the GUI setting "sync" being on. I read the plugin side. The engine side sets the slave port (looper.cpp:1106-1114) and I did not trace every path.
- The exact behaviour of scratch, delay and the Rubber Band stretch. I read the command entry points only.
- Whether overdub start is ever quantised. The code shows only the end waiting on `overdub_quantized`.
- The save-loop writer past the file setup.
- The size of the history in practice. It depends on the memory and on how long each loop is, so the number of undo levels is not fixed.

## Anything odd in the repository

- The documentation (doc/html/parameters.html) describes an older plugin interface (Multi Control with values 0-127, 200 s memory). The code now has more ports, 40 s default and many more commands. The docs and code do not fully agree.
- `plugin.cc` is 5,254 lines and has a very large switch with repeated code per state. Many commented-out blocks remain.
- File `top_marker`, `mac/`, `windows/` and several `macconfigure*` scripts are in the repository. None were opened or run.
- README says a Windows build exists (README_Windows.md). Not read.
- Several `.slb` files (bcf2000, edp4, midiwizard, oxy8) are MIDI binding presets for hardware. They are plain text.
