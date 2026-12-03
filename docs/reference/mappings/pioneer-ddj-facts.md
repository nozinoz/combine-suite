# Pioneer DJ DDJ-400, DDJ-FLX4 and DDJ-FLX6: ready-made mappings (HV-091 a)

**Built from Pioneer's published MIDI message lists. Not tried on hardware:** the user owns none of these units.

## Sources
- The user approved downloading these three PDFs, and nothing else: "(1) approved" (Packaging, 14 Nov 2026).
- They came from AlphaTheta's official download host. AlphaTheta owns Pioneer DJ; the old pioneerdj.com media links now return an error page.
- The PDFs and their full extractions stay outside the repo, in `C:\HvCapture\pioneer-docs\`:
  - `pdf\` holds the PDFs.
  - `extracted\` holds one TSV per model, with one row per message, and the notes.

| Model | File | Bytes | SHA-256 |
|---|---|---|---|
| DDJ-400 | DDJ-400_MIDI_Message_List_E1.pdf | 216534 | c20990e3368511f6e0c0738a21489857e5daa6d805072412c71c4a5e46bb986a |
| DDJ-FLX4 | DDJ-FLX4_MIDI_message_List_E1.pdf | 461206 | e03ac376ebaa2d461c1a2c832c3c182e3579c893a1531944ebac1b5ce620388f |
| DDJ-FLX6 | DDJ-FLX6_MIDI_message_List_E1.pdf | 772930 | a12861c81f1550c35ae446a311951ade2a51cecfc2fd07081f5c405a4f3cfbc2 |

## Code, loading and tests
- **Code:** `app/src/controllers.rs`, `pioneer()` with one `Pioneer` record per model for what differs.
- **How to load it:** Set Up This Rig > Controllers > "Use the ready-made mapping". It goes on the unit's In and Out ports.
- **Tests:** synthetic MIDI with the listed numbers, in `cargo test --release controllers`. They cover every deck of every model:
  - transport, jog, tempo, faders and filter
  - pads in each mode, plus Shift
  - load, browse and crossfader
  - Set Up This Rig recognising each model by its port

## The layout (the same on all three unless stated)
- **Channels:** deck n is on MIDI channel n (status 9n/Bn). The FLX6's decks 3 and 4 are on channels 3 and 4. The browser, load, master, headphones and filters are on channel 7 (B6/96). Beat FX is on channel 5; the FLX6's right-hand Beat FX is on channel 6. The LOADED lights are on channel 16.
- **Shift:** SHIFT is note 0x3F per deck. Shifted controls send their own numbers, and shifted pads use the next channel. The mapping just maps those numbers.
- **14-bit faders and knobs:** CC n is the MSB and CC n+0x20 the LSB. Harvesta reads the MSB only, so moves come in 7-bit steps. The tempo fader's "-" end sends 0.
- **Jog:**
  - Touch: note 0x36, or 0x67 with SHIFT.
  - Platter: CC 0x22 in vinyl mode, 0x23 otherwise.
  - Wheel side: CC 0x21.
  - Shift: platter 0x29; the FLX6's side is 0x26.
  - Values are relative, 0x41 = +1 and 0x3F = -1 (Encoder mode 3Fh/41h).
  - In Harvesta, touching holds the record and turning scratches. Untouched, the jog nudges. SHIFT+jog searches 20 times faster.
  - VINYL mode (note 0x17, out only on the unit) follows Harvesta's Jog Scratch Mode.
- **Pads:** the unit keeps its own pad mode and sends a different note per mode, so no modifier is needed. The pad note is the mode's base plus (pad - 1). Pads are on channels 8, 10, 12 and 14, and SHIFT uses the next channel.
  - Hot Cue (base 0x00): hot cues 1-8. SHIFT deletes the hot cue. The pad LEDs light where a cue is set.
  - Beat Loop (base 0x60): loops of 1/4, 1/2, 1, 2, 4, 8, 16 and 32 beats.
  - Beat Jump (base 0x20): pads 1-4 jump back 1, 2, 4 and 8 beats, and pads 5-8 jump forward by the same amounts.
  - Not mapped: Sampler (0x30), Keyboard (0x40), Pad FX, Key Shift and SP. Scratch. Harvesta has no matching commands yet.
- **Transport:** PLAY 0x0B, CUE 0x0C, BEAT SYNC 0x58, and tempo master on 0x5C. On the DDJ-400 and FLX4, 0x5C is a long press of BEAT SYNC; on the FLX6 it is the MASTER button. CUE/LOOP CALL is 0x51 / 0x53 (previous and next cue).
- **Loops:** IN 0x10, OUT 0x11, RELOOP/EXIT 0x4D, and 0x14 (a long press of LOOP IN) for a 4-beat loop. SHIFT+IN is 0x4C (loop 1/2). SHIFT+OUT is loop x2: 0x4E, or 0x77 on the FLX6.
- **Mixer:** TRIM 0x04, EQ 0x07/0x0B/0x0F, CH FADER 0x13 and CH CUE 0x54 per deck. FILTER is on channel 7 at 0x17 + deck. Crossfader 0x1F, MASTER LEVEL 0x08, headphone MIX 0x0C and LEVEL 0x0D.
- **Browse:** turning sends CC 0x40, where 1-30 is clockwise and 127-98 counterclockwise; SHIFT sends 0x64 (the tree). SHIFT+press is 0x42. LOAD is 0x46 + deck.
- **Beat FX:**
  - DDJ-400 and FLX4: LEVEL/DEPTH is CC 0x02, which maps to dry/wet. ON/OFF is 0x47, with its LED. FX SELECT is 0x63 (next effect). BEAT is 0x4A / 0x4B, mapped to the effect's first knob, down and up.
  - FLX6: two sides with three slots each. LEVEL/DEPTH is CC 0x02/0x04/0x06 and ON/OFF is 0x47/0x48/0x49, mapped to the slot knobs and buttons. BEAT is 0x06 / 0x07.
- **LEDs:** the buttons echo their own note, with 0x00 for off and 0x7F for on: PLAY, CUE, SYNC, CH CUE, LOOP IN/OUT (in a loop), the hot-cue pads and FX ON (DDJ-400/FLX4).

## Not in the lists (open)
- **Port name and USB ids:** no MIDI port name, USB vendor/product id, SysEx or start-up message is printed. Harvesta recognises a port whose name contains "ddj-400", "ddj-flx4" or "ddj-flx6". That is a guess at Windows' port name, to be checked on a unit.
- **Audio:** the units' sound cards use Pioneer's own Windows driver (ASIO), as with the DB2. This hasn't been checked.
- **PDF typos:** the FLX6 list prints TEMPO R's SHIFT row with deck 3's status (B2), which looks like a typo. Harvesta doesn't map shifted tempo.
- **Not sent:** the level meters, jog illumination and pad-mode button LEDs. The pad-mode buttons belong to the unit.
- **Function choices:** what each button does in Harvesta follows its label; Pioneer's lists give numbers only. Examples are CUE/LOOP CALL as previous/next cue, and BEAT as the effect's knob.
