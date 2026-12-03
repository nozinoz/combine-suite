# Heat guard: pre-emptive handling of a new separation (read-only note, 24 Nov 2026)

Source: code reading of stems.rs, stemjobs.rs, heatguard.rs (v1.1-heat-hold 93ae6461) and the hv139i14 report from Packaging (79 C steady, separation at +180 s, 81/84/90/96 C within 9 s, hold_heavy never fired, no level change). No code, no measurement of my own: the start-up cost figures below are not measured, only what the code does.

## 1. What a separation start costs at the start
- A separate child process starts (below-normal priority, never touches audio thread priority). A song the user asked for runs with `--share-half` (half the physical cores, OpenVINO's threads set when the session opens); a library song does not start at all while a deck plays (`may_start`), so the hv139i14 job was a user-asked one.
- In order: the song is decoded, the HT-Demucs model (about 170 MB) is read and the OpenVINO session is created and warmed (the thread count is fixed at that moment and cannot be changed later), then segment after segment runs flat out. Earlier benches: 47-52 s of work per minute of song on the Yoga, i.e. the cores are saturated for the whole job. A 79 to 96 C step in 9 s says the first segments alone are enough.
- Below-normal priority gives the decks the scheduling right of way, not a lower heat output: the same power is drawn, so priority does not help the temperature.
- Existing levers: (a) half the cores (already used for a user request); (b) the child's `slow` pacing: it sleeps as long as each segment took (about half duty) - today it is told `slow` only when three or more Stem Decks play with key lock; (c) thread count at session open (a fixed number per job).
- Can it start gentler? Yes, three ways, in order of effort: (1) tell the child `slow` from the first segment when any deck plays or the temperature is above a line (hours, one condition in `StemJobs::step`, the Pacer exists); (2) a ramp: start `slow` and release to `full` after N segments only while the temperature stays under a line (a small state in the Pacer; the child already takes `slow`/`full` lines at any time); (3) open the session with fewer threads (a quarter of the cores) when decks play (`--share-half` becomes `--share-quarter`; a new flag, slower job, lower power). A ramp over about 60 s with `slow` in the first minute is the cheapest effect per line of code.

## 2. Pre-emptive rule
Proposal, two parts, the second optional:
- **Throttle, not defer (recommended first):** when any deck plays, or the temperature is 75 C or more, a NEW separation starts in `slow` mode (half duty), and a ramp to `full` is allowed only after the temperature has stayed under 80 C for 30 s. A deck's own live stems are never affected.
- **Defer (second step):** when a deck plays AND the temperature is 75 C or more, or any Stem Deck plays, a new separation waits (the existing hold text and "Start now", 2-minute cap), exactly as v1.1-heat-hold does at 85 C. Lowering the hold line from 85 C to 75 C is a one-number change (`HOLD_ON_C`), release at 73 C.
- **Cost to the user:** a song asked for during a set takes about twice as long (slow mode) or waits up to 2 minutes before it starts; library songs already wait for every deck. On a cool machine, or with decks stopped, nothing changes. With the line at 75 C a hot Yoga would hold most separations during a set, which is the intent but will be felt: the status line says why and the click overrides.
- The reading uses the same sampler the guard already has (2 s period), so a 9 s ramp is only caught if the line is far enough below 96 C: 75 C leaves 20 C of room; 85 C left 11 C and was crossed after the job had started.

## 3. Size
- Throttle on start (`slow` from the first segment when a deck plays or temp is 75 C or more): S. stemjobs.rs `step` (one condition, the `told_slow` logic), a heatguard accessor for the temperature, 2-3 tests.
- Ramp (`slow` for the first minute, release only while under 80 C): S-M. stems.rs Pacer or stemjobs (a small state machine), tests on the pure state.
- Defer line 75 C: S. `HOLD_ON_C`/`HOLD_OFF_C` plus an input for "a deck plays"; tests exist for the hold.
- Fewer threads at session open (`--share-quarter`): M, because the child flags, the session and the speed tests change; do only if the throttle is not enough.
- Any of this needs the staggered realistic heat run repeated on the Yoga to show 96 C no longer appears.

## Recommendation (no verdict)
Throttle first (S: `slow` from the first segment while a deck plays or the temperature is 75 C or more, ramp released under 80 C), lower the hold line to 75 C with the deck-plays condition second, and keep fewer-threads for later. Measure the first-segment power by a single run with `slow` forced from the start before deciding on the ramp length.
