# Carbon check session (about 45 minutes)

For the gig sign-off. Everything here is built; it only needs your eye, ear or choice.
Reply with the numbers and a word each (e.g. "1 ok, 2 too thick, 3 ok…"). Anything you skip stays open.

**Before you start**
- On the Carbon, open Harvesta (rc.31, or rc.32 if it's there by then), with the Xone:DB2 on.
- Don't run Traktor and Harvesta on the Carbon at the same time: both would grab the DB2.
- For "next to Traktor 4": put the mini PC with Traktor 4 beside the Carbon, on the same track.
  If the track isn't on both, use the captures in `reference/visual/hv077/` instead.

## A. Waveform (about 15 min)

| # | Check | What "good" looks like | Item |
|---|---|---|---|
| 1 | Colours, next to Traktor 4 | Red where Traktor is red, blue where it's blue, no colour Traktor never shows. Try a kick-and-bass part, a breakdown, a full mix. Check the overview stripe too. | HV-040, HV-077 |
| 2 | Shape | Today's known gap: Traktor's is thinner and spikier. Say how far off it looks, and which mode you play in. | HV-077, HV-070 |
| 3 | Smoothness while playing | Glides steadily, no stutter, no shimmer or speckle, sharp at your display scaling. | HV-019, HV-070 |
| 4 | Look: fitted or classic | rc.29's "fitted" look is the default. Keep it, or go back to "classic"? | HV-077 |
| 5 | Beats across a deck | Does a deck show as many beats as Traktor does at your scaling? (You said the zoom is good; this just confirms it on the laptop.) | HV-077 |

## B. Decks and grid (about 10 min)

| # | Check | What "good" looks like | Item |
|---|---|---|---|
| 6 | Grid: move by 1 beat | The grid shifts one beat, the BPM stays, and the bar counter's 1 follows. | HV-069 |
| 7 | Grid: set downbeat | Beat 1 lands at the playhead. | HV-069 |
| 8 | Grid: BPM ×2 and ÷2 | The grid rescales around its anchor. | HV-069 |
| 9 | Deck colours and spacing | The header, transport, loop row, overview and buttons look like Traktor 4's. | HV-076 |
| 10 | Track-end warning | Flashes red near the end only while playing; a stopped deck doesn't flash. | HV-073 |

## C. Recording (about 5 min)

| # | Check | What "good" looks like | Item |
|---|---|---|---|
| 11 | Recorder level | Record 1 minute on External: GAIN reaches enough level; the meter shows clipping. | HV-075 |
| 12 | Recording list | With Audio Recordings selected, the new file appears without Refresh and plays back what you heard. | HV-071 |

## D. Preferences and stems (about 10 min)

| # | Check | What "good" looks like | Item |
|---|---|---|---|
| 13 | Preferences window | Feels like Traktor 4's: same pages, names and places. Note anything that looks wrong. | HV-078 |
| 14 | Stem deck | Generate Stems on one short track (it takes about twice the track's length on the Carbon) and load it. Four coloured rows; Volume, Mute and Filter each work. First time anyone sees it on screen. | HV-081 |
| 15 | Unanalysed tracks | The pre-gig check flags 3 of your 715 tracks as unanalysed. Analyse them, then run the pre-gig check: it should show 12 of 12. | HV-049 |

## E. Two decisions (about 5 min)

**16. Preferences defaults for a fresh Harvesta.** Your saved settings don't change. Pick H (Harvesta's) or T (Traktor's) for each:

| # | Setting | H: Harvesta | T: Traktor capture |
|---|---|---|---|
| 16.1 | Loading only into stopped Deck | on | off (you asked for off, HV-068) |
| 16.2 | Reset all Deck controls when loading track | off | on |
| 16.3 | Deck Layout > Decks | 2 | 4 |
| 16.4 | Advanced Tabs A/B/C/D | Cue, Cue, Cue, Cue | Move, Cue, Cue, Move |
| 16.5 | EQ Type | Classic | Z ISO |
| 16.6 | Mixer Layout rows | all three on | only the middle one |
| 16.7 | Limiter/Boost Type | Transparent | Maximizer |
| 16.8 | Advanced Tabs layout | one row A-D | 2×2 grid |
| 16.9 | Limiter row order | Enabled, then Type | Type and Enabled on one row |

**17. Crash-report pull.** Today the 10-minute pull of crash reports from the Carbon only runs while Dev's chat is open. Make it a permanent Windows scheduled task on the mini PC (needs your OK), or keep it as it is?

## After the session
- Reqs logs your answers. Dev fixes anything you flag.
- The build you pass gets the v0.5 tag (no more 3-hour tests: you set them to not needed on 10 Nov). It's published only with your OK.
