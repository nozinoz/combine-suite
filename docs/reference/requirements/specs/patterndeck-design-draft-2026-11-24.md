# Pattern Deck (HV-158): design draft and decisions, 24 Nov 2026

Release 1.2. Nothing is built. This note records the first design draft and the decisions the Strategy chat made while the user was away for an hour on 24 Nov, at his word: "its up to you to make decisions and progress the design. for sounds. im ok to take the best of breed or a mix or combine sounds from the better sound libraries. ill go with what you think is best." Every decision here is Strategy's and the user may reverse it.

Read with: `patterndeck-requirements-2026-11-24.md` (the user's twelve answers), `reference/research/patterndeck-study-2026-11-24.md` (functions) and `reference/research/patterndeck-ui-borrowing-2026-11-24.md` (interface elements, code and engines). Canvas source: `reference/design/patterndeck-canvas/` (Mini, Main = Small, Large). The canvas was not viewed rendered by its author.

## 1. Direction (user)
- Three sizes, as the Loop Deck: Mini and Small in one deck slot, Large in two.
- Borrow proven interface elements; do not invent new ones where a good one exists.
- "leaning towards io808": the TR-808 layout (io-808) leads for the step row and is the first candidate for voices and sequencer logic.
- GrooveCell (the user's screenshot) is the model for free play (pads) and sound tuning.

## 2. Layout per size
| Size | What it shows |
|---|---|
| Mini | Header (pattern 1-8, FILL, auto fill, swing, REC); eight lanes: number, name, a 16-step strip that can be clicked, mute, volume dial. |
| Small (default) | The same header; the selected sound's 16 big step buttons; its tuning line (sound picker, volume, tune, decay, FX1, FX2); the eight lanes as thin strips with mute and volume. |
| Large | Header; the selected sound's step row with a lamp per step and a page switch (1-16, 17-32); eight lanes with mute, solo, volume and the choke note; eight free-play pads; the sound tuning panel (volume, tune, decay, start, end; waveform with start and end markers; FX1, FX2). |

Step cells: off = dark; on = loop green; current step = lighter (white when on); fill-only = dashed outline in the accent; groups of four separated by a wider gap. A muted lane is drawn at 40 %. The queued pattern's button has a dashed accent outline until the bar line.

## 3. Decisions made by Strategy on 24 Nov
1. **SHIFT clash (answers 8 and 10).** Unshifted button = mute or unmute that lane. SHIFT + button = play that sound live. Whether a live hit snaps to the grid follows the app's QUANT switch (on = snapped to the step, off = free).
2. **Additions to each sound:** sample START and END (non-destructive, as the Loop Deck trims) and SOLO per lane. Not added: pan, filters, per-sound reverb and delay sends (FX1 and FX2 cover sends).
3. **Sounds, best of breed per voice** (the user: "take the best of breed or a mix"):
   - The default kit stays the 808 SAMPLES Harvesta already ships (they exist, they are known, they cost no CPU).
   - A second, GENERATED kit is planned from the two best open models, chosen per voice after a listening bench: Mutable Instruments Plaits drum models for kick, snare and hats (compact C++ DSP with tone, decay and "snappy" controls), and io-808's models for the voices Plaits does not have (clap, cowbell, toms, rim, clave, cymbal). Hydrogen is not a source for sounds (it is a sampler).
   - The bench (1.2, read-only first): render each candidate voice offline at several tune and decay settings, compare with the shipped 808 samples by ear and by level, CPU cost per voice on the Yoga, then pick per voice. The user listens before the choice is final.
   - "Combine sounds from the better sound libraries": no sample library is downloaded or added until the user names it; the lanes already accept the user's own samples.
   - Declared licences, as facts only: io-808 MIT; Plaits code MIT per its documentation page (its support library was not checked); Hydrogen GPL v2. What may be used is the user's and his lawyer's decision.
4. **Traktor capture sitting:** not run. It needs control of the mini PC's screen and starts the user's Traktor Pro 4; not something to do unattended. The existing capture and the mechanics sheet are enough for this draft.
5. **Engine:** a new eight-lane step engine is needed (today's Pattern Player plays one sound per unit). A read-only engine design note is requested from Packaging, behind the 1.1 work.

## 4. X1 mapping for a Pattern Deck half (APPROVED by the user on 24 Nov, "looks good", with his button change below; not built)
| X1 control | Unshifted | With SHIFT |
|---|---|---|
| Eight bottom buttons | Play sounds 1-8 (the whole sound; snap follows QUANT) | Mute or unmute lanes 1-8 |
| Eight bottom buttons with HOTCUE on | CUE sounds 1-8: the sound plays only while the button is held and cuts on release (starts at once, no snap) | Mute or unmute lanes 1-8 |
| Button LEDs | Lit = lane on; off = muted; a blink on each hit | same |
| Browse encoder turn | Select the sound (lane) | Select the pattern 1-8 (it switches at the bar line) |
| Browse encoder push | Open the sound picker for the selected lane | Only Browser, as on any deck |
| Loop encoder turn | Swing amount | Auto fill: off, 2, 4, 8, 16 |
| Loop encoder push | FILL (a fill for the next bar) | REC on or off |
| FX assign 1 and 2 | FX1 / FX2 for the whole deck (set all, as on the Loop Deck) | unchanged |

Editing steps stays on screen (the X1 MK1 has no pads and only eight buttons per half).

**User, 24 Nov (replaces answer 10 of the requirements and decision 1 in section 3 for the buttons):** "i want to introduce a cue (stab) function for each lane"; asked what cue means: "play only while held"; then: "actually... i was wrong. eight bottom buttons - normal press to play the sound. with hotcue pressed they cue. and with shift pressed we can mute with the same eight buttons." So: normal press = play the sound; HOTCUE layer = cue (plays only while held); SHIFT = mute. HOTCUE follows the X1's existing layer setting (toggle or hold).

## 5. Open points for the user
- Look at the canvas and comment; confirm or change the three decisions above that affect playing (SHIFT, start/end and solo, sounds).
- Approve or change the X1 mapping table.
- Whether a Traktor capture sitting is wanted.
- Step lamps: io-808 inverts the lamp at the current step; the draft uses a white lamp instead. To judge on a real build.
