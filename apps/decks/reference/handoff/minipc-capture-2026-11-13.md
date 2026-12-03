# Mini PC capture: night of 13 Nov 2026

## Rules (Reqs, quoting the user)
- Start after 23:00, and only once the user confirms the mini PC is unlocked.
- Back up Traktor's settings first, then restore them byte for byte at the end and check they're IDENTICAL. Any temporary MIDI mapping goes with the restore.
- Use only NI's own sample stem files (`C:\HvCapture\stems-samples`, read-only) or synthetic/demo files (`C:\HvFxTest\fxtest120.wav`).
- Leave MWB, Citrix and Signal alone. Stop at once on any input that isn't mine, or if the PC locks.
- Close Traktor with WM_CLOSE. Never kill a process.
- Ableton Live is no longer running (Reqs, later on 13 Nov: it had already gone when the user asked to close it, possibly a crash). Only `AbletonAudioCpl`, Ableton's audio driver helper, is left. If Traktor can't open its audio device, check whether that helper or the Ableton USB audio driver is holding it, and tell Reqs. Don't remove anything.
- Mouse Without Borders was closed by the user on all three machines and comes back at the next sign-in on each. Leave it as found.

## Build after the capture
- rc.42 is held. Tonight's batch has f10a199 (the pre-gig DJ line in soaks) plus whatever the capture changes: the stem make-up gain, the stem volume law, the effects and the Maximizer.
- Don't install on the Yoga until Reqs says it's free: the restart retest on rc.41 is running.

## Scope
1. The 16 unmeasured FX at min / mid / max / dry-wet 50 (fxcap loopback recorder, `fxtest120.wav`).
2. The Maximizer (Ozone): its settings page, and the static curve and attack/release at several Boost values and presets.
3. Traktor's FX list (names and order).
4. Stem mastering: one stem file played as a Stem Deck and as a Track Deck, to settle the 0.6-2.7 dB gap (AA, CH, MH, TP).
5. Stem volume law (added 13 Nov):
   - One stem's volume at 0 / 25 / 50 / 75 / 100 %, with the other stems muted. Record the level and fit the law.
   - Harvesta assumes the knob value squared, an estimate (`StemCtl::gain`).
   - The knob is set exactly with a temporary MIDI mapping if Traktor needs one.

## Not now
- No per-hit onset detector for the Pattern Player (Reqs, 13 Nov).
6. HV-092, about 20 minutes (the user: "Proceed"; replacing the decompiled DSP with our own). Knobs are set exactly with a temporary Traktor keyboard mapping (Direct, "set to value"), which goes with the settings restore.
   - Classic EQ low/mid/high at min, 25, 50, 75 % and max: a log sweep and pink noise each.
   - The channel filter: about 8 positions, both sides.
   - FX dry/wet at 0/25/50/75/100 % with one known effect.
   - Classic limiter: stepped levels and tone bursts (static curve, attack, release).

## Result of the cut-down capture (13 Nov, 21:35-22:05, the user's go: "all closed. proceed.")
Only one measurement could be taken. Traktor 4.4.1 ran in WASAPI Shared Mode at 44.1 kHz (the setting file was edited for the run and restored), and a loopback recorder (fxcap) captured the default output.
- **Done:** AA (Artificial Intelligence, NI sample stem file) loaded as a Stem Deck on deck C, all four stems at their default volume, played from the start for 18 s.
  - Traktor's stem deck level against the file's own mix (decoded with Harvesta's loader, no gain), over the same stretch of music:

    | window of the track | file mix | Traktor stem deck | difference |
    |---|---|---|---|
    | 0-10 s | -21.77 dBFS | -24.60 dBFS | -2.82 dB |
    | 11-19 s | -10.44 dBFS | -13.26 dBFS | -2.82 dB |
    | 0-19 s | -13.81 dBFS | -16.61 dBFS | -2.81 dB |

  - The 10 ms RMS peak is -1.7 dB (file -4.41, Traktor -6.08).
  - Harvesta's stem deck is **-1.80 dB** under its track deck for AA. So Harvesta's stem deck is about 1.0 dB *louder* than Traktor's, not quieter: **no make-up gain is needed** for AA. This assumes Traktor's own Track Deck plays the file at unity, which I couldn't check.
- **Not done:** Traktor's stem deck against its own Track Deck (a stem file can't be dragged onto a Track Deck by synthetic mouse input, and its right-click menu only offers "Load into Stem Deck" while the deck is a Stem Deck); the stem volume law (needs exact knob positions); the HV-092 sweeps and the effects. The stem volume law stays the estimated square law.
- **Restore:** Traktor was closed through its File > Exit, the 22 files it added (collection backup, history, cover art) were removed, and Traktor Settings.tsi, collection.nml and Logs\Traktor.log were put back from C:\HvCapture\tk-backup-1113. `diff -rq` says IDENTICAL. No other program was touched; Mouse Without Borders, Citrix and Signal were left alone.
- Files: C:\HvCapture\stemcap (AA_stem_full.wav, the file's levels, fx logs).
