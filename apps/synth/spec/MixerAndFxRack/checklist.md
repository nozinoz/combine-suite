# Mixer & FX Rack: Checklist (`MIX`, `FXR`)

Source baseline: Maschine `3.4.1` (`Mixer.txt`, `EQ.txt`, `FreqShifter.txt`, `Reflex.txt`, `nwl_defines_catalog.txt`), Ghidra DSP findings (`DSP_FINDINGS.md`), and Screenshot 3. All rows start `TODO`.

| ID | Item | Reference Metric / Token | Status |
|---|---|---|---|
| MIX-001 | Top Group selector bar displays `A1 Group A1`, `B1 Group B1`, `C1 Group C1`, `D1 Group D1`, `+` and right-aligned `Master` strip | Group color underline on active group (`A1`) (Screenshot 3) | TODO |
| MIX-002 | Left visibility rail is `32 px` wide with Expand toggle above `1 px` black divider and `IO`, `Plugin`, `Aux` toggles below | `width: 32`, `spacing: 1`, `outer-margin-right: 2` (`Mixer.txt`) | TODO |
| MIX-003 | Sound channel strips (`1..16`) are `71 px` wide with `40 px` color-accented header (`Sound 1..16` / active slot name), `AUDIO IN`, `All | MIDI IN`, insert slot list (`+` / loaded FX dots), vertical fader (`+10..0..-inf`), stereo meter, `Mute`/`Solo`, `GROUP` output, `AUX 1`/`AUX 2` rotary sends, and `MIDI OUT 1..16` | `Bar.SoundChannelHead` `width: 71`, `height: 40`; `HasFocus=true` uses palette color (`Mixer.txt`, Screenshot 3) | TODO |
| MIX-004 | Master / Group summary channel on the right mirrors fader, meter, `Mute`, `MASTER` routing, `AUX 1`/`AUX 2` | Right-hand `Master` / `A1 Group A1` strip (Screenshot 3) | TODO |
| FXR-001 | Horizontal FX module rack (`200 px` height) displays stacked plugin cards (`<noname>` preset header + search icon + module body) with `+` slot add button on the right | `$InternalModuleHeight: 200` (`nwl_defines_catalog.txt`, Screenshot 3) | TODO |
| FXR-002 | `FREQ SHIFTER` card is `316 px` wide with `Coarse` `(31,49)`, `Feedback` `(121,49)`, `Mix` `(211,49)` large orange arc knobs and `Fine` `(31,132)`, `Stereo` `(121,132)`, `Invert` toggle `(210,132)` | `FreqShifter.txt` exact coordinates + 12-pole Hilbert quadrature DSP (`DSP_FINDINGS.md` §5) | TODO |
| FXR-003 | `REFLEX` card is `316 px` wide with `Color` `(31,49)`, `Smooth` `(121,49)`, `Mix` `(211,49)` large arc knobs and `Size` `(121,132)` small arc knob | `Reflex.txt` exact coordinates + 5-allpass + 2-delay Schroeder DSP (`DSP_FINDINGS.md` §6) | TODO |
| FXR-004 | `EQ` card is `633 px` wide with `LOW`, `LOW-MID`, `HIGH-MID`, `HIGH` band headers (`17 px` Y), `OutputGain` `(18,132)`, 4 top Gain knobs `(114, 245, 404, 534; Y=49)`, 6 bottom Freq/Width knobs (`Y=132`), and 4 vertical separators (`89, 192, 351, 480`) | `EQ.txt` exact coordinates + 4-band TDF2 cascade DSP (`DSP_FINDINGS.md` §4) | TODO |
| FXR-005 | Rotary arc knobs render `270°` dark track ring + colored value arc (`#FA7242` orange / active palette color) with centered label below | Matches Screenshot 3 knob visual style (`Lumen` / `NWL` rotary controls) | TODO |
