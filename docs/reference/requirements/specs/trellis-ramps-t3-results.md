# Trellis T3: click-free ramps (V2-T3), results

This is task T3 of [trellis-v1.md](trellis-v1.md), section 3.5.
- **Who and where:** DEV2, 14 Nov 2026, on the mini PC.
- **What it is:** a standalone Rust crate, `trellis_ramps`, about 600 lines with its tests. It uses the standard library only and copies no Harvesta code.
- **Where it is:** outside the repo, in `C:\Claude\ArtCraft\v2-measure\t3-trellis-ramps\` (`src\lib.rs`, `src\svf.rs`, `src\tests.rs`, `SOURCES.txt`).
- **Tests:** 8 offline-render tests, all passing.

## 1. What is built

| Change (3.5) | Part | Length |
|---|---|---|
| Stem mute and unmute; every mute ramps, the DJ's own too (open question 6, proposed "yes") | `GainRamp`: linear, from the gain now. Pressing again mid-ramp turns it around from where it is | 7 ms (6–8) |
| Stem level (second wave) | `GainRamp` | 7 ms |
| Filter, overlay-driven | `FilterSmoother::process(block, end)`: the knob moves from its value now to the block's end value across the block, with coefficients every 16 samples | one block |
| Filter after a seek or a hand jump | `FilterSmoother::jump(to)`: a slew, with the coefficients **every sample** while it runs | 5 ms |
| Second effect on and off | `WetRamp`: wet ramps up from 0 when switched on and down to 0 before the effect is dropped; `idle()` says it can leave the path; its dry/wet amount is smoothed across the block | 10 ms |
| Clean/overlay switch | `Crossfade` between the clean and overlay paths; `on_a()` says clean is reached and the slot can leave the path (bit-identity) | 30 ms |
| Slot effect swap | `Crossfade` between the old and new instance | 20 ms |

The filter is a two-pole state-variable filter in the zero-delay (TPT) form: low pass below centre, high pass above, open at centre. The last 2% of the knob on each side of centre blends into "open", so crossing the centre never switches type with a jump. Every type is plain fixed-size state (`Copy`), and the functions work on the caller's slices: nothing allocates.

## 2. The tests and the click measure

**The measure** follows acceptance test A5. On a loud music-like test signal (bass, mids, a bright top and a little noise, peaks about 0.8):
- the largest sample-to-sample step;
- the largest second difference, which is where a click shows most.

Both are measured around each change. The limit is the same passage's own value, without the change, plus 6 dB (×2), the spec's proposed margin. Each test also renders the hard, unramped change, to show the measure would catch it. Every change lands on a loud sample, the worst place.

| Test | Limit (step / 2nd diff) | Hard change | Ramped | Result |
|---|---|---|---|---|
| Stem mute at a loud sample | 0.126 / 0.095 | 0.578 / 0.606 (caught) | 0.058 / 0.045 | **click-free** (and the unmute) |
| Mute pressed again mid-ramp | | | turns around from the gain now (step under 0.01), back in the distance left only | pass |
| Filter: hand jump from open to almost closed (knob 0.5 → 0.08) | 0.131 / 0.095 | 0.302 / 0.338 (caught) | 5 ms slew: 0.060 / 0.076 | **click-free** |
| Filter: fast overlay sweep, open to closed in one beat | 0.132 / 0.099 | one step a block: 0.055 / 0.023 | interpolated: 0.056 / 0.023 | both click-free (see finding 2) |
| Second effect (an echo) on and off, at loud samples | 0.137–0.140 / 0.105–0.108 | off: 0.475 / 0.466 (caught) | 0.063 / 0.048 | **click-free**; once ramped off, `idle()`, and the output is **bit-identical** to the dry sound |
| 20 clean/overlay switches at random places (the overlay: filter well closed and half level) | per switch | | every switch within its limit | **click-free**; the switch takes 30 ms; after switching to clean the output is **bit-identical** to the raw sound |
| Effect swap (a low pass to a high pass) where the two differ most | 0.098 / 0.094 | 0.377 / 0.397 (caught) | 0.048 / 0.042 | **click-free** |
| Ramp lengths at 44.1 and 48 kHz | | | 7.0 ms | pass |
| Nothing on the audio path allocates | | | all types `Copy`, all buffers the caller's | pass |

## 3. Findings for the spec

1. **The 5 ms filter slew is enough, but only with the coefficients following every sample.**
   - A first version updated them every 16 samples during the slew, and a big jump clicked: 0.199 / 0.273 against 0.131 / 0.095. The jumps of the coefficients themselves were the click.
   - Measured slew times with per-sample coefficients: 2 ms still clicks (2nd difference 0.158 over the 0.095 limit); 5 ms is clean (0.076); 8 ms and over is cleaner still (0.047–0.051).
   - So 5 ms, the user's "musically instant", stays, with per-sample coefficients during a slew (cheap: a slew lasts 220 samples).
2. **Per-block filter interpolation is not needed for clicks.** With a TPT filter, even a fast sweep (open to closed in one beat) stepped once per 512-frame block measures the same as one interpolated across the block (0.023 either way). Interpolating keeps a slow sweep smooth (no "zipper" texture at bigger blocks) and costs little, so the spec can keep it. But the click problem the spec names (3.5's "the filter coefficient also steps per block") is a jump problem, solved by finding 1.
3. **Stem mutes need the ramp, and a 7 ms linear ramp is enough.** A hard mute on a loud sample is 4.6 times the limit; the ramp brings it under the passage's own steps.
4. **Clean is truly bit-identical.** After a fade to clean (and after the second effect ramps off), the output equals the raw input to the bit, so the slot can drop out of the path (A6).
5. **A linear crossfade is right for clean/overlay**, because the two paths are the same song, correlated, and an equal-power fade would bump the level by up to 3 dB mid-fade. For an effect swap between two very different effects (uncorrelated), linear dips about 3 dB in the middle of the 20 ms. That is inaudible at that length, so one linear fade is kept for both; equal power would be a one-line option.

## 4. Not in T3

- **Wiring into the engine:** the stem gains in a stem deck, the deck-owned slots, and the player's block hand-over belong to T4 and T5.
- **Listening.** The spec asks for a check by ear on the Yoga, which comes with the engine work.
- **Open question 12:** whether Harvesta 1 gets the stem-mute ramp is for Reqs to decide. This code would carry over directly: `GainRamp` is 40 lines.
