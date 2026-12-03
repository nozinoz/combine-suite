# HV-231 listening build: cue sheet for the Yoga (DEV5, 27 Nov 2026)

**This is the SECOND block of a light sitting, only if there is time and the Yoga is cool: about 20 minutes, two decks, a few loops (3 to 5), no 16-loop stress, no long runs. The first block (int.63 stems listen and banners) comes first.**

Build: `C:\HvCapture\hv231listen\harvesta_pro.exe`, sha256 `7267cfa301088aefe5a16a82e7f1a8ae322e51c71e1a8a30dd85798893f5b079` (also in `sha256.txt` beside it), commit 705d0a8f (branch hv231-shared-stretcher). `--build-info` says `commit=705d0a8f dirty=no`; its version line still says 1.0.3-int.63, the commit identifies it. Two full suites green at this commit (1415 passed, 0 failed, each). The first listening exe (commit 0108f739, without the log line below) is kept beside it as `harvesta_pro.0108f739.exe`; do not use it. Not in any 1.1 candidate; it joins v1.2 after you have listened.

**What changed, in one line:** loops at the same tempo now share ONE key-lock stretcher (loops keep their pitch when the tempo changes). Cheaper: 16 loops cost about 1 ms per callback instead of 2.8 ms. Today's question is only: does it SOUND and FEEL right?

## Who sets what
The Yoga tester starts the app from the launcher with the switch for that run and writes the run's name in the log. You set nothing.
| Run | Launcher setting | What it is |
|---|---|---|
| **A** (about 8 min) | none (defaults) | shared stretcher + smoother setting + quick hand-stop repair |
| **B** (about 5 min) | `HARVESTA_LOOP_INSTANT=0` | A without the quick hand-stop repair |
| **C** (about 5 min) | `HARVESTA_LOOP_SHARED=0` | the OLD way (one stretcher per loop): the reference |
(`HARVESTA_LOOP_SPLIT=0` = A without the smoother setting: only if run A has flutter, item 6, and there is time.)

## Proof that a switch took effect (for the tester)
Each time a Loop Deck is made, the health log gets one line of kind `loop_decks`, for example:
`deck made: shared on, split on, instant off; HARVESTA_LOOP_INSTANT='0' (read as off)`
Grep the health log for `loop_decks`. Expected per run: **A** `shared on, split on, instant on` and no raw values; **B** `instant off; HARVESTA_LOOP_INSTANT='0' (read as off)`; **C** `shared off; HARVESTA_LOOP_SHARED='0' (read as off); shared off: split and instant are not used`. A raw value other than `0` (a typo, `1`, `2`) shows as `(read as default on)`: only `0` turns a switch off. One line per Loop Deck made (two decks: two lines).

## Steps, each short (do them in this order in each run; two decks, 3 to 5 loops recorded at one tempo)
1. **Nudge the tempo** a few percent (deck pitch fader or TAP): loops keep their pitch, stay in tune with each other, nothing drops out?
2. **Stop one loop by hand** (not on the beat): gone at once, or does it ring on?
3. **Mute one loop by hand:** same question.
4. **Stop one loop ON the beat** (quantised): ends exactly on the beat?
5. **Start a loop on the beat, and swap a loop at the bar:** on the beat? (A new loop plays slightly off pitch for a moment before it settles; as before.)
6. **After step 2 or 3 in run A:** any flutter, chorus or wobble on the loops that keep playing, especially long held notes, for about a twentieth of a second?
7. **Move a loop's level and change its trim:** feels slow? (Known, see below.)

## Known limits, in plain words
- **A fourth stop before the same beat:** stopping four loops one by one inside one beat while others keep playing: the fourth is heard late (about a quarter of a beat). Stopping several at once is fine.
- **A stop pressed in the last 10 ms before the beat** can end up to 7.6 ms late.
- **Trim changes** are slower: the old way takes about 7 ms, the shared way about 126 ms (a quarter of a beat); level moves slide in about a tenth of a beat late.
- **Hand stop or mute in run B (`INSTANT=0`):** about 125-145 ms late (0.26-0.30 beat at 124 BPM). In run A about 35-50 ms (a tenth of a beat).
- The Loop Deck key-lock switch takes effect about 90 ms later than before.

## How you say what you heard
Per run (A, B, C) and per step: **fine / odd / bad** plus a few words, and the time on the clock if something sounds wrong (the tester notes the run and time). **The two questions that matter:** (1) in run A, is a hand stop or mute quick enough? (2) in run A, any flutter after a gesture (step 6)? Those decide whether the quick repair stays on by default.
