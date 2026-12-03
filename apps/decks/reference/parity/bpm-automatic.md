# BPM Range Automatic (rc.40)

The user's answer of 13 Nov 2026 was "Build Automatic": Traktor's Automatic BPM Range, as the fresh-install default. Saved settings keep their value.

## What Traktor says

Traktor Pro 4 manual, Preferences > Analyze Options: Automatic "uses artificial intelligence techniques to help improve the tempo and downbeat results". Its example is that Drum and Bass tracks get tempos in the 170 BPM range instead of 85 BPM. Traktor's model isn't known and isn't copied.

## What Harvesta does

The code is in `app/src/track.rs` (`BPM_AUTOMATIC` and `detect`).

1. The beat is found exactly as with Standard: the tempo comb in 85–170 BPM.
2. Its octave is then chosen: half, the same or double tempo, within 55–240 BPM.
   - Each candidate is scored by the comb at its own best point, within 1 %.
   - The score is weighed by a log-normal preference centred on 125 BPM, 0.45 octaves wide.
   - Where half and double are about equally likely, the octave nearer 125 wins: 174 over 87, 90 over 180. Strong evidence for another octave also wins.
3. The exact tempo and grid fit (autogrid.rs) run afterwards, as before.
4. Saved analyses record that they came from Automatic, so a change of setting re-analyses. `ANALYSIS_VERSION` is unchanged: Standard's results are bit-identical to before.

## Measured against the user's Traktor

- **Data:** the user's Traktor 3.11.1 collection, analysed there with BPM Range Automatic (`Browser.BPMRange.Mode` = 9 in both of its settings files). That is 216 tracks in the read-only audio copy `C:\Users\nosta\HarvestaTestAudio` (see grid-sync-verify.md).
- **How:** `cargo test --release grid_verify::automatic_against_traktor -- --ignored --nocapture`, with HARVESTA_AUDIO set.

| 216 tracks | Standard 85-170 | Automatic |
|---|---|---|
| Same tempo as Traktor (within 2 %) | 207 | 207 |
| Within 0.02 BPM of Traktor | 207 | 207 |
| Tracks where Automatic differs from Standard | — | 0 |

The 9 tracks where both disagree with Traktor are the same nine counted as "beat counted differently" in grid-sync-verify.md.

| Track | Traktor's tempo | Harvesta's | Relation to Harvesta's |
|---|---|---|---|
| 4 | 186 | 124 | 3:2 |
| 8 | 187.5 | 125 | 3:2 |
| 10 | 89.01 | 118.68 | 3:4 |
| 14 | 61 | 122 | half |
| 18 | 236 | 118 | double |
| 19 | 86.25 | 115 | 3:4 |
| 26 | 62 | 124 | half |
| 70 | 56.5 | 113 | half |
| 159 | 125 | 166.67 | 3:4 |

For house tracks at 124, the 3:2, half and double answers look like Traktor's own octave choices rather than better ones. Which count is right is for the ears.

**Rules tried and dropped**, on the comb peaks of every track over 50–250 BPM (`grid_verify::dump_tempo_peaks`):
- A soft preference over all tempos, 55–240, reached 208/216, since it fixed track 159. But on a bare 174 BPM click track it chose 116, a 2:3 tempo, because the preference outweighed the comb.
- Choosing the octave of the comb's best tempo over the whole wide range gave 202. Five house tracks went to 4:3.

**What this collection can't show:** it's mostly house (109 tracks at 120–125 BPM). There's no Drum and Bass or hip-hop in it to show the octave choice at work on real music. That is covered by synthetic tests (`track::tests::automatic_finds_174_where_standard_halves_it_and_keeps_90`):
- kicks at 174 BPM: Standard gives 87, Automatic gives 174;
- 90, 124, 128, 140 and 160 BPM stay as they are;
- a bare click at 62 BPM gives 124 with both settings.

## HV-183: drum and bass (18 Nov 2026)

Traktor 4.4.1 Automatic gives all seven HV-183 generated songs at their own tempo (Carbon window, 18 Nov): drum and bass at 170, 174 and 176, a kick on every beat at 174, a bare click at 174, hip-hop at 90 and house at 124. Harvesta halved drum and bass at 174 and 176.

- **Rule:** when Automatic's answer is 80-96 BPM and its double is at most 192, the snare band (1-5 kHz onsets, where a kick or bass has no energy) is checked. If it repeats as strongly every beat of the slow tempo as every two beats (`backbeat_ratio` above 0.7), the tempo is doubled. Drum and bass read at half speed has its snare on every slow beat; hip-hop has it every other beat.
- **Generated songs:** all seven now match Traktor. The drum and bass ratios are 0.84-1.31; hip-hop is 0.22 (`tempo_hv183.rs`, `hv183_measure`).
- **This collection:** 208 of 216 at Traktor's tempo with Automatic and with Standard, and no track changes between them (`grid_verify::hv183_automatic_against_traktor`, HARVESTA_HV183_COLLECTION). The rule never fires on it.
- A first try used a 150 Hz-2 kHz band: kick bleed there turned the ratio around and doubled hip-hop to 180.
- `ANALYSIS_VERSION` is unchanged: saved analyses change only through the opt-in re-analysis, and grids edited by hand (HV-177) are never touched.
