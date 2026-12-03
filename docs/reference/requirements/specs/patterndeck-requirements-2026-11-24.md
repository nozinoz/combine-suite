# Pattern Deck (HV-158): the user's requirements, 24 Nov 2026

Release: Harvesta 1.2 (user: "leave it in v1.2. it needs the same level of work as loopdeck."). No build yet. Reference study: `reference/research/patterndeck-study-2026-11-24.md` (24 ideas, sources). Asked and recorded by the Strategy chat.

## Form factor (user, 24 Nov)
- Same form factor as the Loop Deck, in three sizes: **Mini** and **Small** in one deck slot, **Large** across two deck slots. Verbatim: "I think all we need is 3 sizes. single deck would have mini and small. then the two deck view would be the Large ... that goes for both Loopdeck and Patterndeck."
- A small pattern sequencer is the model. Full products (Maschine, Ableton, Serato Studio) are excluded as references.
- **8 sounds per deck** ("8 seems good").

## The twelve answers
User, verbatim: "1. b. 2. a. 3. b. 4. c 5. b 6.b 7.a 8. c 9. a 10.a, with b on SHIFT. 11. a, b and c. 12.a."

| # | Question | Answer |
|---|---|---|
| 1 | Steps per pattern | 16, with an optional second page to 32 |
| 2 | Patterns per deck, and switching | 8 patterns; a switch waits for the end of the bar |
| 3 | Where the 8 sounds come from | The built-in 808 kit, plus the user's own samples on any lane |
| 4 | Fills | Both: a FILL button (a fill for the next bar, then back) and an automatic fill every 2, 4, 8 or 16 bars |
| 5 | What a fill is made of | Marked steps inside the same pattern that play only during a fill |
| 6 | Swing | One amount for the whole deck |
| 7 | Step values | On or off only (no accents) |
| 8 | Live hits on the X1's eight buttons | Both snapped to the grid and free, switched by SHIFT |
| 9 | Recording live hits into the pattern | Yes, with a record switch |
| 10 | The eight buttons by default | Mute and unmute the 8 lanes; SHIFT plays the 8 sounds live |
| 11 | Controls on each lane | Volume dial, mute, tune, decay, and "closed hat cuts open hat" |
| 12 | The FX-unit Pattern Player | Kept; the deck is added beside it |

## One conflict to settle with the user
Answers 8 and 10 both use SHIFT. Answer 10 gives SHIFT + button = play the sound live. Answer 8 asks for SHIFT to switch live hits between snapped and free. Proposed resolution (Strategy, not yet confirmed): SHIFT + button plays the sound live; whether the hit snaps to the grid follows the app's existing QUANT switch (on = snapped, off = free).

## Assumed, not asked
- Patterns and kits are saved with the user's Harvesta data; the deck remembers its last pattern.
- Not chosen from the study and therefore out: per-step accent or velocity, per-lane swing, drum sounds lifted from a playing track's drum stem (later), a separate fill pattern, patterns longer than 32 steps, more than 8 patterns per deck.
- Shared with the Loop Deck by intent: SYNC and MASTER, a length selector (16 / 32 steps), FX1 and FX2 for the deck and per lane, the muted accent, delete with undo where it applies.

## What exists today (from the study)
The Pattern Player is an FX-unit mode that plays ONE sound per unit from an 8-sound 808 kit, with 8 patterns of 16 on/off steps per sound; a pattern change takes effect at the next step. The Pattern Deck needs a new engine that plays 8 lanes together, bar-quantised pattern switching, fill-only steps, swing, tune and decay per lane, a choke rule, live hits and recording.

## Next steps (1.2, after the Loop Deck)
1. A design canvas with the three sizes, as for the Loop Deck, for the user to look at and comment on.
2. An engine design note and size from a DEV.
3. The X1 mapping table for the user's approval.
