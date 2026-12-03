# HV-077: waveform working session, prep (2026-11-08)

## The same track in both apps

- Track: NI's factory demo "Bumpin Flava - Bumpy" (`C:\ProgramData\Native Instruments\Traktor Pro 4\Factory Sounds\`). It's not the user's music and it ships with Traktor 4 on both machines.
- Traktor 4.4.1: capture `../traktor-4.4.1/p2/deckA-playing.png`, deck A at -0:59 (82.3 s of 2:21).
- Harvesta: the ignored test `hv077_render_a_real_track_on_deck_a` renders it headless:
  ```
  cd app
  $env:HV077_TRACK="C:\ProgramData\Native Instruments\Traktor Pro 4\Factory Sounds\Bumpin Flava - Bumpy.mp3"
  $env:HV077_POS="82.3"; $env:HV077_LAYOUT="Extended"
  cargo test --release hv077 -- --ignored
  ```
  Output goes to `app/target/hv077/<layout>.png`.
- Side by side: `bumpy-side-by-side.png` (Traktor on top, Harvesta with HV-070 below, scaled to the same width).
  - Both have the playhead in the middle.
  - Traktor's capture is at a wider zoom: about 4 times the time span. Match the zoom before judging the shape.

## What the side by side shows (first look)

1. **Colour range.**
   - Traktor's hue runs the whole wheel from column to column: red/orange on kicks and bass, green, cyan and blue on hats, violet.
   - Harvesta's stays mostly cyan/blue, with pink where the bass is.
   - Harvesta mixes three fixed band colours. Traktor looks like a continuous hue taken from the spectrum's balance, at high saturation.
2. **Height and headroom.**
   - Traktor's waveform uses about half the strip height, with thin spiky fringes.
   - Harvesta's fills almost the whole strip and looks blocky.
3. **Detail.**
   - Traktor draws fine transient spikes on every column.
   - Harvesta's 256-frame bins, averaged per column, smooth them out.
4. **Contrast.**
   - Traktor's body is bright and saturated, with dark gaps between transients.
   - Harvesta's RMS core is a wide flat band.

## The knobs we can tune with the user

| Area | Knob | Today (v0.5 + HV-070) | Where |
|---|---|---|---|
| Analysis | Band split | One-pole filters at 200 Hz and 2 kHz (3 bands) | track.rs analyse_with |
| Analysis | Resolution | 256 frames per bin (5.8 ms); columns per physical pixel | track.rs WAVE_HOP, wave.rs |
| Analysis | Features per bin | Band RMS, min/max sample, full RMS | track.rs |
| Level | Vertical scale | Linear peak × 0.92; RMS core × 1.0 | wave.rs WAVE_GAIN, draw_column |
| Level | Compression | None. Try amplitude^γ (γ 0.5–0.8) or dB scaling, plus headroom so peaks sit at about 50–60% | wave.rs |
| Colour | Per-band colours | Low red (255,34,34), mid green (50,230,70), high azure (30,110,255) | widgets.rs spectrum_color |
| Colour | Mapping | Highs × 3.4, normalised to the strongest band, bass/mid cubed, pow 1.45, additive | widgets.rs |
| Colour | Alternative | A continuous hue from the low/mid/high balance (a hue wheel) at full saturation | new |
| Brightness | Curve | 0.55 + 0.45 × RMS/0.30; envelope × 0.7, core × 1.15 | wave.rs level_brightness |
| Zoom | Default | -0.75 (52.7 px/s); Traktor's default looks wider | wave.rs |

Suggested way to run the session:
1. Match the zoom.
2. Agree the height and compression.
3. Pick the colour model (bands or hue wheel).
4. Tune brightness and contrast.
5. Check on the laptop at 100% and 150% scaling with the user's own tracks.

## The user's own track, all four colour modes (2026-11-09)

The user's brief: "Choose a dynamic song with strong visual colour range."

How the tracks were picked:
- I shortlisted 12 varied tracks from the Carbon's Traktor 3.11.1 collection (read only) and copied them to the mini PC.
- The ignored test `hv077_score_tracks_for_colour_range` scored each one by how far the low-band and high-band shares spread over the track (p90−p10), plus the loud/quiet range in dB.

| Pick | Track | Low spread | High spread | Dynamics | Why |
|---|---|---|---|---|---|
| Main | Demuja - Call It A Night (Original Mix) | 0.448 | 0.316 | 11.3 dB | Widest spread in both bands of the 12, with clear bass-only, full and hat-led sections |
| Backup 1 | KeyBoy - Viva Blue (Martin Venetjoki's De-Pressed) | 0.387 | 0.234 | 12.5 dB | Second-highest score; strong bass/treble swings |
| Backup 2 | Daniel Ibbotson - Comin' 2 Get You (Attaboy Remix) | 0.335 | 0.254 | 13.5 dB | Bright highs and more dynamics |

What was captured:
- Traktor 4.4.1 on the mini PC, Extended layout, deck A at -01:52 of 4:36 (about 164 s), one capture per Color Mode: `demuja-traktor-<mode>.png` (3840x2120).
- Harvesta was rendered with `HV077_POS=164 HV077_LAYOUT=Extended HV077_MODE=<mode>`.
- The stacks are `demuja-side-by-side-<mode>.png`, built with `tools/visual/stack.ps1`. Traktor's deck A is on top and Harvesta's below, both scaled to 1800 px wide.
- Traktor ran once, loading from its Explorer node, so nothing was imported into the collection. Its settings were restored afterwards: 411/411 files byte-identical. The 12 copies are deleted on both machines.

First look:
- **Zoom.** Traktor shows about twice Harvesta's time span at the default zoom.
- **Spectrum.** Traktor runs blue/cyan (hats) to orange-brown (kick and bass) to pink/magenta (full mix), with fine, spiky transients. Harvesta paints the kick sections a flat saturated red and only turns pink/violet in the full section.
- **Single-hue modes (Ultraviolet, Infrared, X-Ray).** Traktor uses much of its ramp: near-white on hats, dark on bass. Harvesta stays at the dark-to-mid end. Its `tone()` puts too little weight on the highs, and the body is too tall and solid.
- **Overview strips.** The sections line up well in both apps; Traktor's are dimmer before the playhead.

## rc.29 prep: fitted colours (2026-11-09, day plan item 1)

**Zoom: no change.** Traktor's waveform scrolls at 53 px/s, measured by aligning its columns with Harvesta's analysis. Harvesta's default is 52.7 px/s. The "2× wider" view came from Traktor running unscaled on the mini PC's 4K screen: its deck is about 1790 px wide, against 820 logical px in Harvesta's 1080p render. On the laptop, the beats shown across a deck depend on each app's display scaling. That's a question for the working session, not a zoom change.

**Colours.** There's a new look, "fitted", and the old one stays selectable as "classic": put `classic` in `%APPDATA%\Harvesta\wave_look.txt`.

How it was fitted: 1570 Traktor columns, time-aligned to Harvesta's bands of the same moments (playhead at 163.756 s). The error is the mean |RGB| per column on the rendered image against Traktor (`metric.py` method: coloured pixels, mean per column, matched by time).

| Mode | Classic | Fitted | What changed |
|---|---|---|---|
| Spectrum | 37.8 | 31.6 | mids ×0.62, highs ×2.97, proportional mix, peak 200: orange-red kicks, violet hats |
| Ultraviolet | 39.3 | 19.8 | blue to pale-cyan ramp (Traktor's), steep tone |
| Infrared | 35.5 | 24.1 | brown-orange to cream ramp |
| X-Ray | 32.3 | 22.9 | neutral grey ramp, steep tone (hats near white) |

Old vs new vs Traktor, for the working session: `demuja-old-new-<mode>.png`. Still open, for the user: the waveform's shape (Traktor's is thinner and spikier, with a narrower body) and the brightness of the body.
