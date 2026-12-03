# Vinyl mode research (HV-108 / HV-288 / HV-299), 30 Nov 2026

Facts only, neutral, no keep/cut verdicts. Public pages only; nothing installed or run. Held brother-tool files were read inside their zip files (no extraction, no execution). Scout: Tools and Research. For Strategy and Design Studio.

## 1. "Tactics" (the app in the Tactics video)

**What the planning repo already holds.** The trace audit (`reference/audit/trace-audit-2026-11-29.md`, row 105, 28 Nov) quotes the user: "section detection and named queues... first beat, first drop, first breakdown... auto queue and make it mixable". `requirements/IDEAS-REGISTER.md` line 720 holds the same session under the spelling **Taktix**: "public promo video of an unreleased passion project, seen as 7 screenshots" (IR-210 to IR-219). ROADMAP line 469 and BACKLOG HV-299 say his brother shared Taktix for its "organic, vinyl feel (Serato-like but warmer)". "Tactics" (audit) and "Taktix" (register) look like one app heard or spelled two ways; I treat them as the same and flag that as an assumption.

**Public search (5 searches, 30 Nov):** "Taktix DJ software", `"Taktix" DJ app`, a feature-phrase search (section detection, first drop, first breakdown, auto cue, vinyl deck), and general DJ-app searches. **No public page, store listing, repository or video for Taktix / Tactics was found.** Results were unrelated products (Native Instruments Traktor, Algoriddim djay, Lexicon's cue-point generator, Mixxx AutoDJ notes, Rekordbox auto-cue scripts). No screenshot URLs exist from public pages. The register's "unreleased passion project" matches this: nothing public to cite.
**Not found:** the app's site, the video URL, any screens of its vinyl layout. The seven screenshots mentioned in the register are not stored in the planning repo (no file matching "taktix" found under `reference/`). To go further I need the video link or the seven images from the user or his brother.

**What the repo records about its vinyl-related behaviour (second-hand, from the user's description and the seven screenshots; nothing verified against the app):**
| Item | What it is | For the DJ | Source |
|---|---|---|---|
| Vinyl feel, Serato-like but warmer | the overall look | analog character | ROADMAP 469 |
| Simple analog-feeling mixer | on-screen mixer, hide-mixer toggle (IR-215) | bigger decks when hidden | ROADMAP 469, IR-215 |
| Vinyl-feeling deck layout | deck layout choice; waveforms across the top as an option (IR-216) | alternative arrangement | ROADMAP 469, IR-216 |
| Vinyl-feeling mode of play, plus practice | a way of playing, with a practice element | | ROADMAP 469 |
| Named auto hot cues | Intro, Drop, Outro, first beat, first drop, first breakdown (IR-211) | cues placed and named automatically | IR-211, audit row 105 |
| Key Sync button, Prepare button, version picker, stems column, Enhance | non-vinyl items in the same video | | IR-210..219 |
The register notes "no copying of its look, no specs taken from it".

**Publicly documented comparable (not Taktix), for context only:** Lexicon's automatic cue point generator (lexicondj.com/manual/cue-point-generator) finds drops, breakdowns and fade-outs by machine learning and places cues; its manual notes accuracy depends on genre and that if no first breakdown is found, later drops and breakdowns are not found either. Mixxx's AutoDJ cues wiki (github.com/Holzhaus/mixxx/wiki/Auto-Dj-Cues) discusses single cue points being too volatile across DJ styles.

## 2. The brother's tool: nfc-mixxx-loader / Vinyl View

**Code the project holds.** The user's Downloads folder (`C:\Users\nosta\Downloads\`) holds `nfc-mixxx-loader-1.11.3.zip`, `1.12.0`, `1.19.0`, `1.22.0` (15 Nov) and `standalone-vinyl.zip` (25 Nov). `specs/hv108-vinyl-mode.md` states the project read 1.22.0 only (MIT, Python; "read only, not installed or run"). The planning/code repos hold the spec, the design pictures (`reference/design/hv108-*`) and a HV-288 worktree file `wt-hv288/app/src/ui_vinyl.rs`; a filename search under `C:\Claude` (depth 5-6) found no copy of the brother's source in either repo's reference folders. Mixxx source is under `ArtCraft\vendor-src\mixxx`.

**Newer than 1.22.0? Public check:** two searches for "nfc-mixxx-loader" / "Vinyl View" found no public repository, release page or listing. Public newer-version status is **not determinable**. Locally, the newest brother's file is **`standalone-vinyl.zip` (files dated 24-25 Nov 2026, "Stand Alone Vinyl View, version 1")**, a browser-based player, not a loader update; the README does not name an author or licence. It post-dates 1.22.0, so under the user's cut-off ("After 1.22.0") it is inspiration only. The planning repo does not mention it (search found no reference).

**Vinyl-layout elements in 1.22.0** (from its README, CHANGELOG and the HV-108 spec; this is the code as shipped):
| Element | Behaviour |
|---|---|
| Records | up to four, one per Mixxx deck, drawn as 12-inch vinyl; 2 or 4 decks (F2); corner order configurable |
| No clock, time, BPM or waveform | only visual cues a vinyl DJ gets |
| Rotation | 33⅓ rpm, T-minute track = T × 33⅓ turns; label turns with the position, so scratches and backspins turn it too (`animation = label`/`off`) |
| Needle/stylus | slim wedge at lower right on a Technics-1200-style tonearm arc; at 12 o'clock at start, moves inward, ends where music ends |
| Grooves | concentric rings shaded by loudness averaged per 1.8 s turn; `loudness` stretch; breakdowns show as lighter rings |
| Cut (1.21) | `fixed` (default, 10 min/side, length shows) or `fill` (whole side, like a 12" single) |
| Groove pitch (1.21) | `even` or `variable` (loud passages wider, up to 3:1) |
| Finish (1.22) | `lit` default (light arcs, dark bare vinyl, run-out ring, thin lit rim, 100 mm label) or `classic` |
| Run-out (1.20.1) | one spiral from where the music ends winding to a closed lock groove ~3 mm outside the label |
| Label | embedded cover art clipped to a circle; plain coloured label with no art |
| Cues and loops | main cue and hot cues as 2×2 px dots on their groove; loop as a 1 px half-transparent line, brighter when on; colours configurable |
| Zoom | 1-4 (menu 1-3×) on the stylus area, keys − and + |
| Settings sheet (1.21) | monospaced "lacquer-cutting spec" style, six sections (Record, Cues and loops, Screen, Finding tracks, Connections, Performance), [x] boxes, palette picker, Save as default |
| Keys | H hide text, F2 2/4 decks, F11 full screen, [ ] loudness, M cues/loops, F3 frame rate, test mode keys |
| Loading | NFC card tap announces the file over UDP 9777; Mixxx mapping sends position/state/length by MIDI; pairing by track length within 1 s; manual loads show a blank record or are matched by length/BPM/key/cue data |
| Caching/perf | each record drawn once per track in the background and cached on disk (500 MB default), per-frame cost only a label turn |
| Config editor | `Config-Editor.html` settings editor |
| Fallback | a hand-loaded track shows "waiting for NFC match" |

**Elements in `standalone-vinyl.zip` (post-1.22.0; inspiration only; read from its README, not run):** a two-page record player for a browser, played on a PC, TV or tablet with a phone remote; sleeve and record slide/roll out, record flips and is put away; gold wedge stylus on the real groove (outline when lifted); fade in/out on side start; click grooves to drop the needle, click the label to lift/drop; TV remote and keyboard controls; jacket/inner-sleeve/gatefold packaging drawn from album art or `vinyl.json`, thickness by pressing; Look sliders; background picture or video; a motion engine with 3D flips (flat card in Firefox); a hub (`hub/server.py`) on port 8765 that scans the music folder and measures loudness (optional ffmpeg).

**Harvesta-side status (for context, from the repo):** HV-108 spec freezes the brother's input at 1.22.0; skin 3 matches the "records only" look; HV-288 phase 1 (skin 3, 2 records, no on-screen mixer) is in progress on DEV2 (30 Nov); HV-299 joins HV-108, V2-045, HV-288 and HV-295 into one "vinyl experience" package, design first.

## 3. Could not settle
- Taktix/Tactics: no public page or video found; vinyl-screen details unavailable beyond the register.
- Newer-than-1.22.0 public status of nfc-mixxx-loader: no public page found; local newer item is the 25 Nov standalone zip.
- Who wrote `standalone-vinyl.zip` and under what licence (README silent).
