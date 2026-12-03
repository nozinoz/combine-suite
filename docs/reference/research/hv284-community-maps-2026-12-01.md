# HV-284: community (Mixxx) mappings for three models, sources and coverage, 1 Dec 2026

Facts only, my own rows; no Mixxx code or file copied. Source: the Mixxx project's published mappings, https://github.com/mixxxdj/mixxx, read-only local clone `vendor-src/mixxx` at commit `dc4bf99322bb9a4c59483d24c2c40d1df2d1b726` (15 Nov 2026), folder `res/controllers/`. Nothing downloaded now; nothing run on hardware. Label in Harvesta: "from community mapping (Mixxx), not checked on hardware". Never official or verified.

| Model | Mixxx file (author in file) | Rows used |
|---|---|---|
| Denon DJ MC7000 | Denon-MC7000.midi.xml (+ script, for the play number 0x00) | decks 1-2: play, cue, sync, PFL, key lock, loop 1/2 and x2 (channel 5/6), gain, 3 EQ, filter, channel fader; crossfader |
| Reloop Beatmix 4 MK2 | Reloop-Beatmix-2-4-MK2.midi.xml (no script rows) | decks 1-2 (wire channels 2-3): sync, cue+play, cue, play, hot cue 1, loop 1/2 and x2, PFL, gain, 3 EQ, fader; crossfader, master, headphone mix |
| Behringer CMD Studio 4a | Behringer CMDStudio4a.midi.xml (play is a script row but its number is in the XML) | decks A-B: play, sync, key lock, load, PFL, gain, filter, 3 EQ, fader, pitch (pitch bend); crossfader, headphone mix and volume |

Not covered by any Mixxx file in that clone (stay "Set up by learning"): Reloop Mixon 4, Denon DJ Prime GO, Akai AMX, Rane Performer. Official maker MIDI documents: none found for any of the seven (see the 1 Dec search in the HV-284 thread).
Left out on purpose: jog, pads, FX, LEDs, browse (mostly script-bound in Mixxx); the user learns those.
