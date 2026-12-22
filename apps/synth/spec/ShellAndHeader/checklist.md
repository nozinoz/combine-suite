# Shell & Header: Checklist (`SHL`)

Source baseline: Maschine `3.4.1` (`TopLevel.txt`, `Header.txt`, `Colors.txt`, `LumenDarkTheme.qml`) and user reference screenshots. All rows start `TODO`.

| ID | Item | Reference Metric / Token | Status |
|---|---|---|---|
| SHL-001 | Main window supports small/medium/large size presets and minimum height | `min-height: 631`; presets `1129x631` (browser `1194x631`), `1210x758`, `1500x930` (`TopLevel.txt`) | TODO |
| SHL-002 | Outer root container uses black backdrop with `3 px` margin and `1 px` splitters | `margin: 3`, `background-color: #000000`, `Splitter` width `1 px` (`TopLevel.txt`) | TODO |
| SHL-003 | Core dark surface ramp matches Maschine 3 / Lumen hierarchy | `#181818` (`surface00`), `#262626` (`surface01`), `#323232` (`surface02`), `#3C3C3C` (`surface03`), `#4A4A4A` (`surface04`) | TODO |
| SHL-004 | Text and linework opacity hierarchy renders cleanly on dark surfaces | Content white at `0.96`/`0.64`/`0.56`/`0.24`; borders/lines at `0.36`/`0.16`/`0.08`/`0.04` (`LumenDarkTheme`) | TODO |
| SHL-005 | 16-color Sound/Group/Scene label palette matches Maschine 3 palette | `palette1`/`palette2` 16 vivid hues (`#FF423E` red, `#FF7442` orange, `#FC9824` light orange, `#FFDD1A` warm yellow, ..., `#FF4880` fuchsia) + `#FFFFFF` (`Colors.txt`) | TODO |
| SHL-006 | Top header left cluster shows clean-room `Combine:Forage` mark, `...` menu, Browser toggle, and Mixer toggle | `outer-margin-bottom: 2`; adaptive logo collapse threshold `1299 px` (`Header.txt`) | TODO |
| SHL-007 | Top header center transport bar aligns Rewind, Play, Restart, Record, Loop, `LINK`, Metronome, `BPM`, `SWING`, `SIG`, active Scene indicator, Follow, `1/16 SYNC`, and MIDI/Keyboard icon | `margin-top: 4` on `m_pTransportBar` (`Header.txt`, Screenshot 1/3) | TODO |
| SHL-008 | Top header right cluster shows Master Level slider, CPU meter, Audio engine power toggle, and brand badge | Right-aligned flex spacing (`Header.txt`, Screenshot 1/3) | TODO |
| SHL-009 | Top menu bar (`File`, `Edit`, `View`, `Controller`, `Help`) integrates cleanly with native dark-mode window chrome | Matches Screenshot 1–3 top menu structure | TODO |
