# HV-230: loops and the Master Clock: options (DEV5, 25 Nov 2026)

Evidence: int.58 on the mini PC (`C:\HvCapture\dev5-hv192rep\b3`, health-20261125-191500) and the Yoga's ramp54 log. Sizes are build hours by me plus full suites (a suite is about 11 min). "Changes what the user hears" is marked so Strategy can take it to the user.

## What happens today
Starting a deck while the Master Clock is the master makes that deck the master, and the clock takes its tempo. Every loop recorded at the old tempo now plays at the new one, and **each loop has its own key lock** (Signalsmith stretcher, looprec.rs:264, used in prepare_block looprec.rs:854-878 when the clock differs from the recorded tempo by more than 0.05 %). Sixteen loops make sixteen stretchers, all re-primed in one callback at the change.

## The numbers (mini PC, buffer 480 frames = 10.0 ms period, 16 loops, 2 Loop Decks)
| State | callback mean | callback peak | per loop |
|---|---|---|---|
| no loops (two decks playing) | 0.32 ms | 2.4 ms | |
| 16 loops, clock = recorded tempo | 0.69 ms | 7 ms | 0.02 ms |
| 16 loops stretched (clock +2 %) | **3.1 ms** | **10-18 ms** (25 ms at the change) | 0.15 ms mean, 0.6 ms peak |
The stretchers work in bursts, so the PEAK decides, not the mean: 16 stretched loops already touch the 10 ms period here (20 late callbacks in 7 min). Limit today: about 12-16 stretched loops on the mini PC, **about 6-8 on the Yoga** (its mean was 1.2-1.5 ms at 15 UNSTRETCHED loops, twice the mini PC's 0.69). Yoga estimate, not measured.
**Proposed real target (replaces "well under 1 ms"):** 16 loops at any master tempo: callback mean <= 1.0 ms and peak <= 4 ms (40 % of the period) on the mini PC; Yoga about twice that.

## Options
1. **The master rule** (engine.rs:1633-1666 update_master; `(0..NDECKS).find(|&i| q[i] && !prev[i])` takes the master from the clock for any deck that starts). It matches Traktor 4: the manual (`reference/manuals/Traktor-Pro-4-Manual-English.txt`, "Automatic Tempo Master Assignment") says "when AUTO mode is activated and you start playback on any deck, that deck will automatically become the Tempo Master"; our parity notes record nothing about loops. **1b:** while the Master Clock is master and loops play, a starting deck that is not synced does NOT take the master (loops keep the clock; the deck plays at its own tempo; SYNC still follows the clock). Gain: removes the trigger of the Yoga finding (ten presses = ten flips). Cost: S, 2-3 h, 1 suite, 0 run-time. Risk: low. **Changes what the user hears and does** (a deck started over loops no longer drags the clock). Does not help when the user moves the master's tempo, TAP, or SYNC hand-over: those still stretch.
2. **Re-prime off the burst:** spread the 16 stretcher primes over callbacks (a few loops per callback) with a short crossfade from the plain sound so no loop goes silent. Gain: removes the 17-25 ms spike, not the steady cost. Cost: L, 8-12 h, 2 suites, touches the stretcher state in the audio core. Risk: high (state across callbacks, click on the crossfade). Sound: unchanged after a fraction of a second.
3. **The steady cost:**
   - **3a varispeed when key lock is not wanted:** the code already has the switch (looprec.rs:20-30; the kl-None path at looprec.rs:920/988): the loop follows the tempo by plain resampling, pitch moves with the ratio (+2 % = +0.34 semitone). Gain: back to 0.02 ms/loop. Cost: S-M, 4-6 h (a setting, plus automatic use above N stretched loops), 1-2 suites. Risk: low. **Changes what the user hears** (pitch).
   - **3b one shared stretcher per Loop Deck** for loops with the same recorded tempo (16 stretchers become 2): gain 8x. Cost: L, 12-16 h, 2 suites (per-loop level, mute, trigger timing before the sum; output not bit-identical, tolerance test). Risk: medium-high. Loops recorded at other tempos fall back to their own stretcher.
   - **3c cheaper stretcher tier for loops** (above N loops or under heat): cost S, 3-4 h, but the gain is unmeasured and the sound is lower quality: measure first.
   - **3d hard cap with a notice** (e.g. above 8 stretched loops the rest play plain): S, 2-3 h; honest, audible change.
4. **Tests first** (HV-230): (1) a release test, serial: 16 loops, master tempo change, mean and peak ceiling above (fails today: 3.1/10-18 ms); (2) no loop silent across a master change (each lane's output above a floor in every block); (3) bit-identical loop output where nothing changes (the lane golden fixture, extended). Master-change event (A) is built (branch v1.1-masterevent, tests being finished): who became master, old/new BPM, why, how many loops are stretched.

## Recommendation
Do **1b + 3a (automatic above 8 stretched loops)**: about 7-9 h and 2-3 suites, brings the mini PC to the 0.02 ms/loop figure whenever stretching is not needed and removes the flip. Then re-measure against the target; build 2 (spread) only if the spike still misses 4 ms; keep 3b for later. 1b and 3a change what the user hears (a deck over loops does not take the clock; loops may shift pitch by the tempo ratio): the user decides.
