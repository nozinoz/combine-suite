# Test plan: more automatic testing, less of the user's time

The user, 16 Nov 2026, verbatim: "lets consider that you (and the tester chat) plans out better / more tests of the product, i dont have alot of time to put towards testing so much."

**Goal:** the user's hands-on time drops to a few short sittings per release, for ears and eyes only. Everything else is proved by automatic runs.

Sources: Harvesta-test's answer of 16 Nov (what it runs today, the gaps, the tiers) and the coverage map of all 122 backlog rows ([test-coverage-map.md](test-coverage-map.md)).

## 1. Where we are

| How a backlog row is proved today | Rows |
|---|---|
| Automatic already (three of these tests currently fail: HV-086, HV-094, HV-098) | 77 |
| Could be automatic with a new tool | 17 |
| Needs the user's eyes | 8 |
| Needs the user's ears | 8 |
| Needs the user's hands | 7 |
| Not testable (process, history) | 5 |

- There are 895 tests in the code; 63 need real files or hardware and run only on the Yoga.
- **The user's time today:** about 81 minutes for what is left of 1.0, and about 26 more for 1.0.1 to 1.3.
- **With the tools below:** about 36 minutes for 1.0, and about 11 for 1.0.1 to 1.3. Of the 36, 13 can't shrink: the cold-rig set-up timing (8) and the Mixtrack (5, when one is borrowed).

## 2. The standing test runs

| Run | When | Machine | Time | What it covers |
|---|---|---|---|---|
| **Commit** | Every code change | Mini PC | 5 to 10 min | All code tests, a 1-minute smoke run, grid and load-time checks, screenshots compared with the stored pictures |
| **Release candidate** | Every rc | Yoga with the DB2 | About 45 min | Install and feature check (ASIO, stems), DB2 smoke, cues and loops on the grid, load times, Remix Decks, stems, preview, devices, window, crash recovery, **the Loop Recorder through the real DB2**, and power settings restored after every step |
| **Nightly** | Every night | Yoga, unattended | 5 to 6 h | Multi-core, a 20-minute plain run, the 3-hour stems soak (4 Stem Decks, live stems, key lock), stems on request 10 of 10, a DB2 reset during play, the key-lock bench |
| **Pre-release** | Before each release | Yoga, Carbon, mini PC | About a day | The nightly twice, 8 hours idle with sleep, the same on the Carbon, then the user's short sittings |

**Rules for every run**
- A run that didn't do its job fails as **INVALID**: no loads, no audio, no script steps, or no separation passes. (On 16 Nov a soak ran 12 minutes with no loads and looked fine.)
- Results come as one pass/fail table, with the numbers.
- The DB2 stays in the user's standard position for every run (section 6, point 4): faders fully up, EQs fully open, trims set so the master doesn't clip. Nothing can move them by script.
- Music files are read-only. Test recordings go to a temp folder.

## 3. New tools, in build order

| # | Tool | What it removes from the user | Size | Needs |
|---|---|---|---|---|
| 1 | **DB2 loopback check** (built 16 Nov by Harvesta-test) | Loop Recorder, Mix Recorder and Live Input re-checks; later the DB2 EQ measurements for HV-124 | M | Yoga + DB2 |
| 2 | **A/B listening pack**: short prepared clips, Harvesta against Traktor, one click each | About 26 minutes, once: effects, mixer sound, key lock, EQ types, stems | S | Mini PC |
| 3 | **Look pack**: Harvesta screenshot, Traktor capture and the difference, side by side | About 8 minutes once, then 3 per release | S | Mini PC |
| 4 | **Install, upgrade and uninstall runner** | About 5 minutes per release | M | Yoga |
| 5 | **Scripted screen actions** (menus, right-click, drag) | About 3 minutes per release | M | Mini PC, Yoga |
| 6 | **X1 replay**: recorded X1 button and knob messages played back into Harvesta | 2 to 3 minutes per release | M | Record once on the Yoga |
| 7 | **Mixtrack MIDI replay** | About 5 minutes per release, after its first real sitting | S | Any |
| 8 | **Display, power and sleep events** by script | 2 minutes per release | S | Yoga; **needs the user's OK** (it puts the Yoga to sleep) |
| 9 | **USB fault injection** (port cycle, device off) | About 2 minutes per release | S | Yoga; **needs the user's OK** (admin port cycles) |
| 10 | **Drag from Explorer** by script | 1 minute per release | S | Yoga |
| 11 | **Offline render and reference recordings**: the same input always gives the same output file, compared with a stored one | Catches sound changes nobody meant | M | Mini PC |

Tools 2 to 11 are built after 1.0, in spare capacity, except any that are tiny. Tool 1 runs from rc.62.

## 4. What stays with the user

- **Ears:** sound character (effects, mixer, key lock, stems), with the A/B pack. Once per feature, not per release.
- **Eyes:** the look against Traktor, with the look pack.
- **Hands:** the feel on the X1s and the DB2, a first-time rig set-up, and anything new that has never been judged.
- **Accepted items never come back** to the user. The automatic runs keep them proved.

**Target per release after 1.0:** one sitting of 10 to 15 minutes, only for what is new.

## 5. What the 16 Nov Loop Recorder faults teach

- **Overdub recording the loop itself:** the DB2 loopback check would have caught it. The code tests only imitate the DB2's return path.
- **Playback about 2.5 dB low:** the check would have shown the gap. The app-side level test passes, so the loss may be in the DB2's channel, send or return gain, not in Harvesta. A second run with the loop on the same DB2 channel as the source tells the two apart.

## 6. Decisions for the user

1. OK for test runs to put the Yoga to sleep and wake it (tool 8)?
2. OK for test runs to switch the DB2's and X1s' USB ports off and on, which needs administrator rights (tool 9)?
3. OK to install a virtual MIDI port on the Yoga for controller tests? It is a small free driver; without it, MIDI replay goes straight into Harvesta.
4. **The DB2's position: DECIDED 16 Nov.** The user, verbatim: "DB faders (levels) and EQs are fully open. and trim is set to not clip the master. and this is the basis for all practice and gigs as well as tests." So: channel faders fully up, EQs fully open, each trim set so the master doesn't clip. This one position is the reference for practice, gigs and every test. Harvesta's defaults and levels (the Loop Recorder's default gain included) are judged at this position. Still to confirm with the user: whether "EQs fully open" means the knobs at centre (flat) or fully clockwise.


## 7. Answers (16 Nov)

- **Permissions 1 to 3: yes.** The user, verbatim: "yes". Test runs may put the Yoga to sleep and wake it, switch the DB2's and X1s' USB ports off and on (admin), and a virtual MIDI driver may be installed on the Yoga.
- **The DB2's EQ:** the user, verbatim: "the Allen and Health XONE DB2 has EQ filters (LP,MF,HP) and the sound is unfiltered." So in the standard position the DB2's EQ/filter section passes the sound unfiltered.
- **Virtual MIDI port:** the user, verbatim: "let Harvesta-test check (b) first, and fall back to (a) only if Windows doesn’t have it". (b) is Windows MIDI Services loopback; (a) is loopMIDI (Tobias Erichsen), from its official site only.
