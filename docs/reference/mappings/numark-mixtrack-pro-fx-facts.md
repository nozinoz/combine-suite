# Numark Mixtrack Pro FX - MIDI facts (first draft, private)

Researched 2026-11-13, web only. Every number below comes from ONE underlying source family: the community Mixxx mapping for this exact model, read in two copies (not independent):
- S1 = github.com/h67ma/NumarkMixtrackProFx (archived original; XML + script + README)
- S2 = Mixxx 2.5 branch preset "Numark Mixtrack Pro FX.midi.xml" (raw.githubusercontent.com/mixxxdj/mixxx/2.5/res/controllers/), plus the Mixxx manual page https://manual.mixxx.org/2.5/en/hardware/controllers/numark_mixtrack_pro_fx (behaviour only, no numbers)

No Numark MIDI implementation chart was found. VirtualDJ/Serato pages list no numbers. So NOTHING here is "confirmed by 2 independent sources".

Method caveat: the files were read through a summarising fetch tool, not a raw download. Transcription errors are possible; S1 and S2 agreed on every number both showed. Verify on the real unit with a MIDI monitor before trusting any row.

Notation: status = message type + channel (0x9n Note On, 0x8n Note Off, 0xBn CC; n = channel-1, so 0x94 = channel 5).

## 1. How the unit talks
- Deck 1 main buttons/knobs: channel 1 (0x90/0xB0). Deck 2: channel 2 (0x91/0xB1). (one source)
- Pad section, loop buttons, pad-mode buttons: channel 5 for deck 1 (0x94/0x84), channel 6 for deck 2 (0x95/0x85).
- Master/headphone knobs: channel 15 (0xBE). Crossfader and browse knob: channel 16 (0xBF). Load buttons and browse push: 0x9F (channel 16).
- FX section: channel 9 (0x98/0x88/0xB8) and channel 10 (0x99/0x89/0xB9). The two FX knobs (dry/wet, param) are listed on 0xB8 for both units; how the unit distinguishes unit 1 from unit 2 is UNCONFIRMED.
- Shift: either Shift button (note 0x20 on ch1 / ch2) changes the numbers sent by some controls, on BOTH decks (Mixxx manual). Shifted variants are different note numbers on the same channel (Play 0x00 -> 0x04, Cue 0x01 -> 0x05, pads 0x14-0x1B -> 0x1C-0x23). An app can just map the shifted numbers.
- Pitch fader: 14-bit pair, MSB CC 0x09, LSB CC 0x29, per deck channel (S2 XML rows; S1 script summary said no 14-bit, but the XML rows exist). All other faders/knobs: plain 7-bit CC, no LSB rows seen.
- Jog wheel: turn = CC 0x06 on ch1/ch2, 7-bit relative: 0-63 forward, 64-127 backward (value minus 128); neutral boundary 64 (S1 script). Touch (platter top) = Note 0x06 on ch1/ch2, 0x7F down, 0 up. Mixxx manual: top of wheel scratches when scratch mode is on, bends pitch when off; outer edge always bends pitch; Shift+jog seeks. How edge vs top is SIGNALLED on the wire is NOT stated: UNCONFIRMED. Scratch mode toggle button = Note 0x07 per deck.
- Browse knob: relative, 0x01 = down, 0x7F = up (S1). FX param encoder: 0x01 = +, 0x7F = - (S1).
- USB audio: NOT found in any source. Retail pages only say 24-bit, 44.1 kHz, USB bus powered, 1 RCA master pair, 1/4" and 1/8" headphone jacks, Cue Mix and Cue Gain knobs (headphone mix is hardware). Class-compliance, channel count (4 out / 2 in?) and whether the cue is a separate USB pair: UNCONFIRMED. Mic is mixed in hardware (Mixxx manual).
- Startup: SysEx to leave demo mode, see section 3.

## 2. Controls (input from unit)
All rows are source S1+S2 (same mapping): confidence "one source" unless stated. Number shown hex (decimal).

| Control | Type | Channel | Number | Value / behaviour | Shift variant | Confidence |
|---|---|---|---|---|---|---|
| Play/Pause D1 / D2 | Note | 1 / 2 | 0x00 (0) | press | Shift: 0x04 (4) (stutter in Mixxx) | one source |
| Cue D1 / D2 | Note On+Off | 1 / 2 | 0x01 (1) | press 0x90 / release 0x80 | Shift: 0x05 (5) | one source |
| Sync D1 / D2 | Note | 1 / 2 | 0x02 (2) | press | shifted input number unconfirmed (LED shows 0x03) | one source |
| Shift D1 / D2 | Note On+Off | 1 / 2 | 0x20 (32) | press/release | - | one source |
| Scratch toggle D1 / D2 | Note | 1 / 2 | 0x07 (7) | press | - | one source |
| Bleep D1 / D2 | Note On+Off | 1 / 2 | 0x08 (8) | press/release | - | one source |
| Load D1 / D2 | Note On | 16 | 0x02 / 0x03 (2 / 3) | press | shift = preview deck in Mixxx; shifted number unconfirmed | one source |
| Jog turn D1 / D2 | CC | 1 / 2 | 0x06 (6) | relative, <64 fwd, >64 back | Shift+jog seek: number unconfirmed | one source |
| Jog touch D1 / D2 | Note | 1 / 2 | 0x06 (6) | 0x7F touch, 0 release | - | one source |
| Jog outer edge (pitch bend) | ? | ? | ? | ? | ? | unconfirmed |
| Pitch fader MSB D1 / D2 | CC | 1 / 2 | 0x09 (9) | 14-bit high | - | one source |
| Pitch fader LSB D1 / D2 | CC | 1 / 2 | 0x29 (41) | 14-bit low | - | one source |
| Pitch bend - D1 / D2 | Note On+Off | 1 / 2 | 0x0C (12) | press/release | Shift: 0x2C (44) (pitch range in Mixxx) | one source |
| Pitch bend + D1 / D2 | Note On+Off | 1 / 2 | 0x0B (11) | press/release | Shift: 0x2B (43) (keylock in Mixxx) | one source |
| Loop D1 / D2 | Note | 5 / 6 | 0x40 (64) | press | Shift: 0x41 (65) (reloop) | one source |
| Loop 1/2 D1 / D2 | Note On+Off | 5 / 6 | 0x34 (52) | press/release | Shift: 0x36 (54) (loop IN) | one source |
| Loop x2 D1 / D2 | Note On+Off | 5 / 6 | 0x35 (53) | press/release | Shift: 0x37 (55) (loop OUT) | one source |
| Pad mode: Hot Cue | Note | 5 / 6 | 0x00 (0) | press | - | one source |
| Pad mode: Auto Loop | Note | 5 / 6 | 0x0D (13) | press | - | one source |
| Pad mode: Fader Cuts | Note | 5 / 6 | 0x07 (7) | press | - | one source |
| Pad mode: Sample | Note | 5 / 6 | 0x0B (11) | press | Shift: 0x0F (15) (sample bank 2) | one source |
| Pad mode: Beatjump (Cue-mode button, Shift per README) | Note | 5 / 6 | 0x02 (2) | press | - | one source |
| Pads 1-8 (same numbers in every mode; the app decides meaning) | Note On 0x94/0x95, Off 0x84/0x85 | 5 / 6 | 0x14-0x1B (20-27) | press/release | Shift: 0x1C-0x23 (28-35) | one source |
| FX unit enable D1 / D2 | CC per XML | 9 / 10 | 0x03 (3) | value 2 treated as 1 by script | - | one source (type looks odd, verify) |
| FX dry/wet knob | CC | 9 | 0x04 (4) | encoding unconfirmed | - | one source |
| FX param knob | CC | 9 | 0x05 (5) | 0x01 = +, 0x7F = - | Shift = param 2 (number unconfirmed) | one source |
| FX tap (BEATS) U1 / U2 | Note On+Off | 9 / 10 | 0x09 (9) | press/release | - | one source |
| FX select buttons (6): prev U1 0x00 ch9, set-beatgrid 0x01 ch9, prev U2 0x02 ch9, next U1 0x03 ch10, quantize 0x04 ch10, next U2 0x05 ch10 | Note On+Off | 9 / 10 | 0x00-0x05 | press/release | - | one source |
| EQ High (Treble) D1 / D2 | CC | 1 / 2 | 0x17 (23) | 7-bit | - | one source |
| EQ Mid D1 / D2 | CC | 1 / 2 | 0x18 (24) | 7-bit | - | one source |
| EQ Low (Bass) D1 / D2 | CC | 1 / 2 | 0x19 (25) | 7-bit | - | one source |
| Filter knob D1 / D2 | CC | 1 / 2 | 0x1A (26) | 7-bit | - | one source |
| Gain/Trim D1 / D2 | CC | 1 / 2 | 0x16 (22) | 7-bit | - | one source |
| Channel fader D1 / D2 | CC | 1 / 2 | 0x1C (28) | 7-bit | - | one source |
| PFL / Cue (headphone) D1 / D2 | Note | 1 / 2 | 0x1B (27) | press | - | one source |
| Crossfader | CC | 16 | 0x08 (8) | 7-bit | - | one source |
| Crossfader alt (fader-cuts, inverted) | CC | 2 | 0x08 (8) | 7-bit | - | one source (purpose unclear) |
| Master volume | CC | 15 | 0x23 (35) | 7-bit | - | one source |
| Headphone volume (Cue Gain) | CC | 15 | 0x2F (47) | 7-bit | - | one source |
| Headphone mix (Cue Mix) | CC | 15 | 0x27 (39) | 7-bit | - | one source |
| Browse knob turn | CC | 16 | 0x00 (0) | relative 0x01 / 0x7F | Shift: CC 0x01 (1) | one source |
| Browse knob push | Note On | 16 | 0x07 (7) | press | Shift: 0x06 (6) | one source |
| Back button | - | - | - | - | - | unconfirmed |
| Fader start | - | - | - | - | - | unconfirmed |
| Mic volume | - | - | - | hardware only | - | one source (no MIDI) |

Pad modes in the Mixxx mapping: Hot Cue 1-8; Auto Loop 1/16..8 beats; Fader Cuts (hardware-handled after the SysEx); Sample 1-8 and bank 2 (9-16); Beatjump 1/16..8 beats. The sources list 8 pad note numbers per deck; whether the unit has 4 visible pads per layer is TO CHECK on the unit.

## 3. Outputs (to unit)
Lit = velocity 0x7F; the script uses 0x01 for off (0x00 may also work: unconfirmed). Same note as the button, usually the same channel as the input.

| LED | Status | Note | Shifted note | Confidence |
|---|---|---|---|---|
| Play D1/D2 | 0x90/0x91 | 0x00 | 0x04 | one source |
| Cue | 0x90/0x91 | 0x01 | 0x05 | one source |
| Sync | 0x90/0x91 | 0x02 | 0x03 | one source |
| Scratch | 0x90/0x91 | 0x07 (lit at init) | - | one source |
| PFL | 0x90/0x91 | 0x1B | - | one source |
| Bleep | 0x90/0x91 | 0x08 | - | one source |
| Pad mode Hotcue / Auto loop / Fader cuts / Sample / Beatjump | 0x94/0x95 | 0x00 / 0x0D / 0x07 / 0x0B / 0x02 | Sample 0x0F | one source |
| Fader cuts dim-lit value | 0x94/0x95 | 0x07 with velocity 0x09 | - | one source |
| Loop / Half / Double | 0x94/0x95 | 0x40 / 0x34 / 0x35 | 0x41 / 0x36 / 0x37 | one source |
| Pad LEDs 1-8 | 0x94/0x95 | 0x14-0x1B | 0x1C-0x23 | inferred (same as input) |
| FX buttons 0-2 | 0x88 | 0x00 / 0x01 / 0x02 | - | one source |
| FX buttons 3-5 | 0x89 | 0x03 / 0x04 / 0x05 | - | one source |
| Tap | 0x88 | 0x09 | - | one source |
| VU meters | 0xB0 / 0xB1 | CC 0x1F | - | one source (range unconfirmed) |
| Jog light ring | - | - | - | unconfirmed |

Init / handshake SysEx (S1 script, one source):
- Leave demo mode: F0 7E 00 06 01 F7
- Request status: F0 00 20 7F 03 01 F7
- Enable fader cuts on bottom pads: F0 00 20 7F 03 F7
- Shutdown on app exit: F0 00 20 7F 02 F7
The sources do not say plainly whether LEDs fail without the demo-mode message.

## 4. Could NOT find
- Any official Numark MIDI implementation chart; the official user guide was not opened.
- A second independent source for any number (VirtualDJ/Serato/Traktor pages give no note numbers).
- USB audio: class-compliant?, channel count, separate cue output.
- Jog outer-edge wire signal; jog shift-seek number; jog light-ring messages.
- FX dry/wet encoding and how unit 1 vs unit 2 knobs differ on the wire.
- Shifted FX param, shifted Load, Sync shifted input number, Back button, Fader start, pad LED colours/brightness values.
- Whether the unit has 4 or 8 physical pads per deck.
- Exact LED off value (0x01 vs 0x00).
- Different models (Mixtrack Pro 3, Platinum FX, Pro II, original Pro) were NOT used.

## Sources
- https://github.com/h67ma/NumarkMixtrackProFx
- https://raw.githubusercontent.com/mixxxdj/mixxx/2.5/res/controllers/Numark%20Mixtrack%20Pro%20FX.midi.xml
- https://manual.mixxx.org/2.5/en/hardware/controllers/numark_mixtrack_pro_fx
- Retail pages (americanmusical.com, bhphotovideo.com) for hardware specs only
