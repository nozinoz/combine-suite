# Numark Mixtrack Pro FX: ready-made mapping (HV-083)

**Built without the hardware, unverified.** The user doesn't have the unit ("we will have to do our best without the hardware"). Every number comes from one source family, so treat it as unconfirmed until it has been tried on a unit. The sources and the confidence of each number are in `numark-mixtrack-pro-fx-facts.md`.

- Code: `app/src/controllers.rs`, `mixtrack_pro_fx()`, a Harvesta Generic MIDI mapping built in code from those facts (numbers only; no other program's mapping code or files).
- How to load it: Set Up This Rig > Controllers > "Use the ready-made mapping", next to the unit's MIDI port. The mapping goes on the unit's In and Out ports and replaces any other mapping on that port.
- Tests, all with synthetic MIDI: `cargo test --release controllers`.
  - Transport, faders, jog touch, turn and Scratch button.
  - The pad modes.
  - The jog on a loaded deck (scratch distance, nudge and its release, Scratch off).
  - The file reads back with its SysEx.

## What it does (per deck unless stated)
- **Transport:** Play/Pause, Cue, Shift+Cue (Cue-Play), Sync, PFL, Load (channel 16 notes 2 and 3).
- **Jog wheel** (new in Harvesta: Jog Turn, Jog Touch, Jog Scratch Mode On):
  - Touching the top holds the record. Turning while touched scratches: a full turn is 1.8 s of track, as at 33 1/3 rpm.
  - Turning untouched on a playing deck nudges the tempo (1 % per tick, at most ±20 %). The nudge ends 80 ms after the wheel stops.
  - On a paused deck, the wheel moves the playhead.
  - The Scratch button switches touch-scratching off and on. Its LED shows the state.
- **Pitch:** the pitch fader (MSB only, 7-bit), pitch bend -/+, Shift+bend+ for key lock.
- **Mixer:** Gain, EQ high/mid/low, Filter and channel fader per deck. Crossfader, master volume, headphone volume and headphone mix.
- **Loops:** Loop (auto loop), Shift+Loop (reloop), 1/2, x2, Shift+1/2 (loop in), Shift+x2 (loop out).
- **Pad modes:** the unit doesn't report its mode, so each pad-mode button sets the deck's pad-mode modifier (M2 for deck 1, M3 for deck 2), and the pad rows have that modifier as their condition.
  - Hot Cue: pads 1-8 are hot cues 1-8. Shift+pad deletes the hot cue. The pad LEDs light where a cue is set.
  - Auto Loop: pads 1-8 set a loop of 1/8, 1/4, 1/2, 1, 2, 4, 8 or 16 beats.
  - Beatjump: pads 1-4 jump back 1, 2, 4 or 8 beats, and pads 5-8 jump forward by the same amounts. The jump size also becomes the loop size, as with Traktor's beat jump.
  - Fader Cuts: the unit does this itself, so the pads do nothing in Harvesta.
  - Sample: not mapped. Harvesta has no sample-slot command for pads yet; that belongs to Remix Decks.
- **Browse:** the browse knob scrolls the list. Shift+browse moves through the tree.
- **FX:** unit 1 and 2 on, dry/wet, the parameter encoder, effect previous/next per unit, and BEATS tap.
- **LEDs:** Play, Cue, Sync, PFL, Scratch and Loop per deck, plus the pad LEDs in Hot Cue mode.
- **Start-up SysEx** (new in Harvesta: a mapping's `sysex=` lines): `F0 7E 00 06 01 F7`, the demo-mode exit. It is sent once the mapping's named Out port is there, and again whenever the ports change. It is never sent to All Ports.

## Still open (needs a unit)
- Every number (one source).
  - Pitch fader and browse directions.
  - FX on: the type and value it sends. FX dry/wet: the encoding.
  - The loop-active LED number.
  - The LED off value (0x00 or 0x01).
  - Whether the unit has 4 or 8 pads.
- The jog's resolution: ticks per turn is estimated at 1024. Change Rotary Sensitivity on the Jog Turn row if a turn scratches too much or too little.
- The outer-edge signal, and Shift+jog seek.
- Pad-mode LEDs, the jog ring and the VU meters are not sent.
- **Audio:** the plan is the unit's class-compliant USB audio over WASAPI in Internal mixing, with master on 1/2 and cue on 3/4 if it has 4 outputs. Not checked.
- The MIDI port name: Harvesta recognises any port whose name contains "mixtrack pro fx".
- A 1-hour mix.

## The 5-minute check when a unit is available
1. Plug it in. In Set Up This Rig > Scan, the unit should show under Controllers. Press "Use the ready-made mapping".
2. Open Preferences > Controller Manager and its MIDI monitor. Press and turn each control once and compare what it does with its row: transport, jog (touch, turn and Scratch), pads in each mode, loops, mixer, pitch, browse and FX.
3. If a row doesn't work, use Learn on it. If a control runs backwards, tick Invert. Note each correction in the facts file.
4. Play a track. The LEDs should light; if none do, check whether the demo-mode SysEx went out (the health log says "start-up SysEx sent").
