# HV-129 Key match: how other tools match keys, against DEV1's build (desk work)

Status: desk work, 2026-11-17, by DEV3. Sources: Mixxx's source (read only, facts only), public HTML documentation, the local TP4 manual, and the Engine DJ User Guide v5.3.0 (downloaded with the user's OK, read only). No REA run and nothing downloaded. Compared against DEV1's build on v1.1-keymatch: `app/src/keymatch.rs`, uncommitted in the Harvesta-101 worktree. The user picks; nothing here is a recommendation.

## Comparison

| | Target deck | Key used for the target | The rule | Largest shift | Tritone | Mode | Key Lock | Unknown key |
|---|---|---|---|---|---|---|---|---|
| **DEV1's build** | the tempo master when it plays, else the **loudest** other playing deck with a known key | the heard key: with Key Lock on, the key moved by the shift and fine offset; with Key Lock off, moved by 12·log2(speed) | the **exact** key (the relative key when the modes differ), the shortest way round | ±6 semitones | goes down (−6) | never changes; a target in the other mode counts as its relative key | turns Key Lock on (per the row) | refuses, with a status line saying why (3 cases) |
| **Mixxx** (source) | the sync leader if it is a deck, else the first playing sync deck, then the first playing deck, then the first stopped deck with a BPM. **List order, not volume.** | the target's heard key, including its pitch adjust and its **cents** offset | the **nearest compatible key**: the exact key or a fifth-related neighbour (one step on the circle of fifths), whichever is the smallest shift | **±2 semitones** | ±1 (a neighbour is 1 away), sign by the raw distance | never changes; mode mismatch compared against the relative key | **not touched**; with "lock original key", turning Key Lock on afterwards resets the shift and loses the match | silent; nothing happens |
| **rekordbox 7.2.19** (observed, Carbon window 17 Nov; docs) | the playing master deck | the target's key as rekordbox analysed it | the **nearest compatible key**: exact, relative, or a fifth neighbour, whichever needs the smallest shift (see the table below) | ±2 in every case seen | — | never changes mode; across modes it uses the relative key | **turns Master Tempo (Key Lock) on**, and shows KEY RESET; turning KEY SYNC off keeps the shift | not tried |
| **Serato DJ Pro** (docs, low) | not documented. It needs the Pitch 'n Time DJ pack. | not documented | picks "compatible keys" automatically, or the user chooses one | not documented | not documented | not documented | the Pitch 'n Time key lock | not documented |
| **Engine DJ** (software manual v5.3.0, p.19; forums) | the **Lead** deck (manual); "the other active deck", with at least 2 decks playing (forums) | not documented | Key Sync Mode: **Strict** takes the same key or its relative key (7A to 7B). **Fuzzy** also allows the relative keys of the lead track's dominant and subdominant (one Camelot step either side). | not documented | not documented | Strict allows the relative key (the other mode) | Key Lock is a separate toggle (p.7); not said to be needed or switched on | not documented |
| **Traktor Pro 4** (manual) | **no key-match button.** It has Key Lock, semitone up and down, the Key knob, Persist Key, Resulting Key (key plus cents), and browser key highlighting against the Master or the focused deck. Its manual advises staying within ±2 semitones. | | | | | | | |
| **VirtualDJ** (manual-only) | a Key Sync button and an Auto Match Key option | not documented | not documented | not documented | | | | |
| **djay Pro** (manual-only) | manual shift ±12 semitones; "fuzzy" matching in djay Pro AI is unconfirmed | | | | | | | |

## rekordbox Key Sync, observed (Carbon window, 2026-11-17)

Deck 1 holds the test track rekordbox reads as **Bm**. Deck 2 holds each target, playing as master. KEY SYNC was pressed on deck 1 (stopped). The keys are rekordbox's own readings; it read my synthetic major chords D, E and F♯ as minor, so those keys are used as rekordbox saw them.

| Master's key | Deck 1 after KEY SYNC | Why |
|---|---|---|
| Am | Am, −2 | exact |
| F♯m | Bm, ±0 | a fifth neighbour (Camelot 11A next to 10A): already compatible, no shift |
| B♭m | B♭m, −1 | exact |
| C (major) | Am, −2 | C's relative minor |
| Em | Bm, ±0 | a fifth neighbour (9A next to 10A) |
| Dm | Am, −2 | Am, a neighbour of Dm, is closer than an exact Dm (+3) |
| Am (another track) | Am, −2 | exact |

- It works with the synced deck stopped.
- KEY SYNC off leaves the shift in place, and KEY RESET clears it.
- Master Tempo comes on.
- **So rekordbox's rule matches Mixxx's (source) and Engine DJ's "Fuzzy" mode, not DEV1's exact match.**

## Where DEV1's build differs (for the user to decide)

1. **The rule and the shift size:** DEV1 matches the **exact** key, with shifts up to ±6 semitones. Mixxx and rekordbox take the **nearest compatible key**, so a shift is never more than ±2. Engine DJ offers both: **Strict** (the same or relative key) and **Fuzzy** (adds the dominant and subdominant neighbours).
   - Example: C major against an F♯ major master. The build shifts −6 semitones, a "chipmunk" amount. Mixxx shifts ±1, to a harmonic neighbour of F♯ (B or C♯).
   - Traktor's own advice is ±2 semitones at most, for sound quality.
   - HV-129's acceptance (1) already says "or its nearest harmonic neighbour, choosing the smallest shift". The build does not do that yet.
2. **Which deck is the target when the master isn't playing:** DEV1 takes the loudest; Mixxx takes list order. The row says "the loudest or most recently started"; the build implements the loudest only.
3. **Key Lock:** DEV1 turns it on, as the row asks, because a key shift only sounds with Key Lock on in Harvesta. Mixxx leaves Key Lock alone; there, turning it on afterwards can reset the match.
4. **Cents:** Mixxx also copies the target's cents offset, so a deck pitched to −30 cents is matched exactly. DEV1 rounds to whole semitones; its fine offset counts toward the heard key, but the result is whole semitones.
5. **Unknown key:** DEV1 says why in the status line; Mixxx does nothing silently. This matches the row's acceptance (4).

## What the desk work could not settle

The target deck, the tritone rule and the mode handling are undocumented for:
- rekordbox Key Sync;
- Serato's Key Sync;
- Engine DJ's shift limit and tie handling (its modes are now known from the manual).

Ways to settle them:
- REA of rekordbox and Serato, through V2.0 REQ's tooling, if the user agrees;
- a run on the Carbon, where rekordbox and Serato are installed, in a research window;
- the Engine DJ guide, already read: it does not document these.

## Send-back ledger

The rows are in `reference/parity/rea/ledger-rows-hv129.md`.
