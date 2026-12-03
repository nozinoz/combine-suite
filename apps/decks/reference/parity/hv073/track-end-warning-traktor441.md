# HV-073: Traktor 4.4.1's Track End Warning, measured (mini PC, 12 Nov 2026)

How it was measured:
- NI demo track "Bumpy" on deck A, played from 19 s before its end (warning time 30 s).
- The top-left quarter of the 3840×2160 screen was captured 238 times in 8 s (30 frames a second).
- Traktor's settings were backed up first and restored byte for byte afterwards.

**Rate:**
- On about 835 ms, off about 835 ms. The half-periods measured were 818–867 ms, median 834 ms, so the rate is **0.60 Hz** at a 48 % duty cycle.
- It switches hard: no frame in 238 fell between 20 % and 80 % of the swing.

**What flashes:**
- Only the **played part of the overview stripe**, from its left edge to the playhead. The unplayed part, the waveform, the time display and the title don't change.

**Colour:**
- Red rises by about 150 (R_on ≈ 0.90 × R_off + 150); green and blue don't change.
- Averaged over the played part: (181, 38, 49) on, against (34, 38, 49) off.

**Harvesta before (rc.32):**
- 2 Hz.
- A red layer, (200, 0, 0) at alpha 90, over the whole stripe.
- A red border.

**rc.33:**
- 0.6 Hz.
- Red added to the played part only (`WARN_RED`, premultiplied (150, 0, 0, 0)).
- No border.
