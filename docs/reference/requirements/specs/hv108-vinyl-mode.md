# HV-108 Vinyl mode: build spec

Owner: V1+ REQ. Version 1.1 (after 1.0; not part of the 1.0 bar). Row: BACKLOG.md HV-108, which holds the user's decisions in their own words. This file turns them into behaviour a developer can build and test. Lines marked **Open** wait for the user (questions go through V2.0 REQ). Lines marked **Rec** are V1+ REQ's recommendations, not decisions.

Reference: the NFC Mixxx Loader 1.22.0 (updated from 1.19.0 on 2026-11-15) with Vinyl View, written by the user's brother for the user (MIT). It was read only, not installed or run. Approved look: `reference/design/hv108-vinyl-photo.png` (made by `make_hv108_photo.py`, 2f9344b); the white and gold 1200 and the user's mixer template are in `reference/design/refs/`.

**The brother's versions: requirements until a cut-off, then inspiration.** The user, 2026-11-15, verbatim: "we will get to a point where we need to stop incorporating my brothers choices and input, and refer to them as inspiration." **Cut-off set (user, 2026-11-15, verbatim: "After 1.22.0"):** this spec is frozen on his input up to and including 1.22.0. Anything newer is inspiration only: it goes to V2.0 REQ for IDEAS-REGISTER.md and is judged under best of breed, not folded in here.

Facts this spec relies on (checked 2026-11-15): Harvesta draws its screens with eframe/egui 0.37. The Yoga is a ThinkPad X1 Yoga 3rd gen: 1920 × 1080, Intel UHD 620, touch screen, no NFC device. A ready-made Mixtrack Pro FX mapping exists (app/src/controllers.rs, HV-083); the unit is on delivery.

## 1. What it is

The user, 2026-11-15: "a vinyl style way of DJing, giving you vinyl feel, and it's also something for guests to play at a party." The aim is to "mimic vinyl DJing as it would have been in yr 2000": two turntables and a two-channel mixer on screen, played from a platter controller, with records loaded by placing a physical NFC disc on a reader or by picking a sleeve from an on-screen crate.

## 2. Switching in and out

- **Vinyl** is a new entry in the layout selector at the top of Harvesta, after the existing ones (Essential, Extended, Mixer, Parallel, Preparation, Browser).
- Switching to Vinyl saves the current settings that Vinyl mode changes, then applies these:

| Setting | In Vinyl mode |
|---|---|
| Decks | 2 (A and B); C and D hidden and stopped from loading |
| Mixing | Internal mixer, drawn as the two-channel mixer (section 5) |
| Key lock | Off (pitch changes the key, as on vinyl) |
| Sync, quantise, snap | Off; their controls hidden |
| BPM, time, waveforms, phase meter, beat grid | Hidden |
| Browser | Hidden; the crate (section 7) or NFC discs replace it |
| Effects units | Off and hidden |
| Stems | Off and hidden |
| NFC listening | On, if a reader is present (section 6) |

- Switching to any other layout restores every saved setting exactly.
- If a deck is playing when the user switches in or out, the switch waits with a short notice ("stop both decks to switch") rather than changing key lock or mixing under a playing track (decided 2026-11-15: "I Accept. Continue").

## 2a. Skins × modes

The user, 2026-11-15, verbatim: "for vinyl mode there are 3 visual skins id like to introduce. and 2 modes. (Skin 1) the skin we designed this evening (skin 2) a turntable and mixer in the same themes and visual design language as harvesta itself. which is not realistic. (skin3) as attached, vinyl only. (mode 1) vinyl DJ mode (mode 2) vinyl DJ mode playing as jukebox (auto)"

Vinyl mode is one behaviour with three looks. Any skin works in either mode, giving six combinations from two independent settings:

| | DJ mode (section 8) | Jukebox mode (section 8) |
|---|---|---|
| **Skin 1: photo-real** | gold 1200s and the Vestax-style mixer (approved: reference/design/hv108-vinyl-photo.png) | same look; Harvesta plays the queue |
| **Skin 2: Harvesta style** | the same turntables and mixer drawn in Harvesta's own flat design language (specs/design-system-note.md), not realistic. **To design** | same |
| **Skin 3: records only** | the brother's Vinyl View look: a grid of large records with no turntables or mixer (reference/design/refs/hv108-skin3-vinyl-only.webp) | same |

**What every skin shares (the behaviour, not the look):** the deck rule, NFC discs and the crate, the record drawing in section 4 (grooves, cut, finish, label, cue and loop marks, stylus), 33/45 and pitch, the internal mixer and its controls, the Mixtrack mapping (section 9) and the Yoga gates (section 10). A skin changes only what is drawn and where.

**Skin decisions (user, 2026-11-15, via V2.0 REQ, verbatim: "s1. make (skin 3) the default for now. s2. yes. s3. default is 2. 2 to start; 4 when Vinyl mode goes to 4 decks s4. as youve recommended."):**
- The default skin is skin 3 (records only), for now.
- Skins can be switched while decks play: only the look changes, the sound never stops (unlike switching out of Vinyl mode).
- Skin 3 shows 2 records to start, and the 4-up grid once Vinyl mode has 4 decks.
- Skin 3 has no on-screen mixer: the Mixtrack and the keyboard mix, and each record has a small level meter.
- Skin 2 is parked: the user is designing it outside (Gemini or Stitch); its design comes back as a reference when ready.

**Visual specifics (user, 2026-11-16, via V2.0 REQ and Packaging, verbatim: "1. skin 3. yes.ecords run off the edge of the screen. 2. 2x2 pixel dots. 3. yes. also, for skin 1 remove (trim) the surrounding background, its empty space."), after the user found both previews needed "alot of work":**
- Skin 3: the records are large enough to run off the screen edges.
- Cue marks are 2 × 2 pixel dots; loops are a 1 px arc at 50 % opacity.
- Harvesta's header (the HARVESTA bar with the Essential, Extended and Vinyl tabs) stays visible in Vinyl mode.
- Skin 1 is trimmed to the hardware, edge to edge, with no empty background; any leftover strips are filled in the panel colour.

**Skins are files** (the decided shared, versioned skin format; 1.1 list item 2). Each skin is a folder Harvesta reads: its picture layers, the position and size of each control, and which section-4 options it shows. Adding a skin later is data, not code. Skin 1 is the first skin built in this format; skins 2 and 3 are the same format with different layers.

**Skin 3 in detail** (the brother's look, inside the 1.22.0 cut-off):
- large records in a grid, cover art as the label, a stylus marker, the deck number in its deck colour, and the file name under each record;
- arrows to page between decks when there are more decks than fit;
- no turntable or mixer is drawn: the deck and mixer controls come from the controller (the Mixtrack) or the keyboard, and the mixer still runs inside Harvesta; a small level meter sits under each record;
- 2 records side by side to start; the 4-up grid when Vinyl mode has 4 decks.

**Skin 3 design from the user (16 Nov, Figma).** The user shared https://www.figma.com/design/oq9bbTvPQKdjupICvLpPRS ("DJ — four-deck visual demonstration", 1600 × 920; copy at reference/design/refs/hv108-figma-four-deck-records.png). The user, verbatim: "1. this is the design for 'skin3' 2. both. play position and needle marker. 3. grab and scratch." This design is now the reference for skin 3 and replaces the earlier picture where they differ:
- **Layout:** a 2 × 2 grid, one quadrant per deck on a near-black background. Each record is very large and cropped by its quadrant, with the centre label near the top edge and the rest of the disc running off the screen.
- **Label:** the track's cover art fills the centre label, with a black spindle hole. With no cover art, a plain label.
- **Deck number:** top-left of each quadrant, in the deck colour: 1 white or neutral, 2 blue, 3 green, 4 orange.
- **File name:** small, light grey, bottom-left of each quadrant.
- **The gold wedge** on the vinyl is both the play position and the needle marker. It sits where the stylus is, so it moves inwards along the groove as the track plays, while the record turns under it.
- **Grab and scratch:** grabbing a record with the mouse or touch holds and scratches it, as in skin 1 (hold, drag to scratch, pull-back, backspin, release to play on, with the motor ramp). The wedge follows the needle position as the record is moved.
- **Not drawn:** no turntable, tone arm, mixer or buttons. Control is from the controller and keyboard, as already decided for skin 3, plus the level meter under each record.
- **Open detail:** the wedge's exact path, start radius and end radius come from the section 4 record drawing (cut and run-out).

## 3. Screen layout (1920 × 1080 on the Yoga; skin 1, with skin 2 laid out the same way)

- Left turntable (deck A), the mixer in the middle, right turntable (deck B), as in the approved picture. The mixer is narrow: about a fifth of the width.
- A thin status strip along the bottom: NFC reader state (section 6), the active mode (DJ or Jukebox, section 8), short notices (for example "both decks playing"). It hides with the brother's "clean" option (H).
- The crate opens over the lower part of the screen (section 7).
- Everything is drawn from photographic layers, not vectors (the user rejected vectors: "I want a 1 to 1 visual replica"): a static base image per turntable and for the mixer, plus moving layers (platter and record, label, tone arm, pitch slider cap, 33 and 45 buttons, start/stop, strobe dots, mixer knobs, faders and meters, the cue lights).
- Logos stay out. In their place: "Harvesta" and "Vinyl Mode" in each maker's style; muted felt wordmarks on the slipmats; the Harvesta mark and wordmark in muted red on the mixer (approved).

## 4. The turntables

Behaviour follows the brother's Vinyl View, plus the deck hardware the user asked for.

**Record (from Vinyl View 1.22.0, kept as the brother designed it; the user: "keep my brothers decisions"):**
- 12 inch at 33⅓ rpm: a track of T minutes is T × 33⅓ turns.
- **Cut** (1.21.0), a setting:
  - `fixed` (default): every track at the same groove spacing, 10 minutes to a side (`side_minutes`), so a track's length shows. A short track fills only the outer grooves; a longer one is squeezed to fit.
  - `fill`: every track spread over the whole side, like a 12-inch single, so every record looks full.
- **Groove pitch** (1.21.0), a setting: `even` (default), or `variable`, where loud passages get more room and quiet ones are packed closer, as a lathe's pitch computer does.
- **Finish** (1.22.0), a setting: `lit` (default), matched to a photo of a real 12 inch: the grooves catch the light in two opposite arcs, the bare vinyl near the label is nearly black, a crisp ring marks where the music ends, the run-out turns catch a little light, the rim is a thin lit lip, and the label is the standard 100 mm. `classic` brings back the earlier look exactly.
- **Run-out** (1.20.1): one spiral from where the music ends, at the stylus, winding in to a closed lock groove just outside the label.
- Groove shading from loudness, averaged per turn (about 1.8 s), with `loudness` at 30 (steps of 10).
- The centre label is the cover art embedded in the file (`cover_art`, on by default). No art: a plain label with the deck letter. The label turns with the record (`animation = label`), or the record stands still with only the needle moving (`off`).
- Cues as coloured dots on their groove, 2 × 2 pixels by default (`cue_size = 2`, 1.19.1); main cue #EBEBF0, hot cues #E64646 #F09632 #F0D73C #64CD5F #46C3CD #5A7DEB #AA69E1 #EB6EAF. Loops as a 1-pixel line along the grooves at 50 % opacity, #5AEB82 while looping, #467D69 when set but off. The stylus and cue marks always follow the record picture on screen.
- Zoom 1 to 3× on the stylus area.
- The record picture is drawn once per track in the background and cached on disk; a changed look setting redraws in the background, and the old picture stays until the new one is ready (1.20.0). Each frame only rotates the platter layer.
- No BPM, clock or waveform.

**Vinyl mode settings sheet** (from 1.21.0): Vinyl mode has its own on-screen settings, opened from the status strip, laid out like the brother's printed lacquer-cutting spec: monospaced, numbered sections, dot leaders, [x] boxes, colours from a palette. In Harvesta the sections are Record (finish, cut, pitch, side minutes, loudness, label turns, cover art, zoom), Cues and loops, Screen (2 or 4 decks, full screen, hide text, frame rate), NFC (reader, on/off, lock cards) and Performance. His "Finding tracks" and "Connections" sections are not needed, because Harvesta knows each deck's file and needs no MIDI or UDP link. **Save as default** keeps the choices in Harvesta's settings; without it, changes last until Harvesta closes (as in 1.20.0). Keys as in his tool where they don't clash with Harvesta's: H hide text, F2 2/4 decks, F11 full screen, − and + zoom, [ and ] loudness, M cues and loops.

**Needle options (user, 2026-11-16, via V2.0 REQ, verbatim: "perhaps we can offer (on a settings page in 'preference') a couple of choices and colours for the needle, which includes orientation (vertical, horizontal, inline with the groove)"; the user picked "2 two-tone needle"):**
- A **Vinyl Mode** page in Preferences (an addition the user asked for, so allowed under HV-078's "no additions unless the user asked"), with:
  - **Style:** slim, two-tone (default) or needle.
  - **Colour:** from a palette; default yellow.
  - **Orientation:** vertical, horizontal, inline with the groove (along the groove's tangent at the play point), or radial (pointing to the centre, as today; kept as a fourth option).
- The skin sets the defaults; the user's choice overrides them for every skin.
- The same settings appear in Vinyl mode's on-screen settings sheet; both write the same setting, saved with Preferences and with the sheet's "Save as default".
- Changing a needle setting redraws only the needle layer, at once, with no record redraw and no effect on audio.

**From the user's skin 1 test (2026-11-16, via V2.0 REQ), verbatim: "i tested Skin1 and some of the record playing elements are missing. pulling the record back. gentle start / stio. click and drag to pick up the needle and release to drop on the record. also the mixer dials arent marked properly.. also tiurning them moves the markings along with it."** Required in every skin that draws a turntable:
- **Pulling the record back (backspin):** dragging the record against its direction (touch or mouse) turns it back and the audio rewinds with it; letting go returns it to play at the motor's speed.
- **Gentle start and stop:** the 1200-style motor start and brake (about 0.5 s), as decided in Q-B, on both start/stop and the Mixtrack's play.
- **Tone arm by hand:** click (or touch) and drag the tone arm to pick it up; the sound stops while it is lifted; releasing it over the record drops the needle at that groove and the track plays from there; released off the record, it returns to its rest.
- **Mixer knobs:** each knob has a proper printed scale on the faceplate (as on the mixer template); only the knob cap with its pointer turns, and the printed scale stays still. In the skin format this is two layers per knob: a static scale and a rotating cap.

**Deck hardware (user, 2026-11-15):**
- **Start/stop** button: starts or stops the platter. A short motor start and brake like a 1200: the record takes about half a second to reach speed and to stop, so it feels like vinyl (decided 2026-11-15: "I Accept. Continue").
- **33 and 45** buttons: work like the real thing (user: "(a) would be cool"). 45 plays the track 45 / 33⅓ = 1.35 times faster, with the pitch going up and the platter turning faster. 33 is normal speed.
- **Pitch slider**: ±8 % as on a 1200 Mk2, with a hidden ±16 % option in Settings (decided 2026-11-15: "I Accept. Continue").
- **Strobe dots** on the platter edge that stand still at 0 %, +3.3 % and +6 % (and -3.3 %, -6 %), lit by the strobe light, as on a 1200. **Rec**; cheap and very "vinyl".
- **Tone arm**: the needle moves from the outer groove to the inner groove as the track plays, along a 1200 arm's arc (Vinyl View's geometry). Cartridge drawn Ortofon-style, without logo.
- **Needle drop**: touching or clicking the record surface lifts the arm and drops it at that groove, so the track jumps to that point. **Rec:** drop by touch and mouse only, not from the controller.
- **Hand on the record**: touching the platter (touch screen, mouse, or the Mixtrack jog top) holds and scratches the record. Spinning it backwards rewinds, as on vinyl.

## 5. The mixer

Decided (user, via V2.0 REQ): the user's two-channel template, gold Vestax PCV-275 style, no logo.

| Control | Per channel (A, B) | Harvesta function |
|---|---|---|
| TRIM | yes | channel gain |
| Hi, Mid, Lo | yes | channel EQ (the HV-092 EQ pick, Traktor's Classic EQ today) |
| CUE | yes | headphone pre-listen (PFL) |
| SIGNAL light | yes | lights with the channel's level |
| LEVEL fader | yes | channel fader |
| Crossfader | one | crossfader |
| MASTER meter, CUE meter | one each | master level, headphone level |
| Master LEVEL | one | master volume |
| SPLIT CUE | one | cue on one ear, master on the other |
| PHONES LEVEL | one | headphone volume |
| Phones jack | one | drawn only |

- No isolators, mic, line 4, effects, input selectors, SUB channel or balance knobs.
- **Crossfader curve:** a sharp scratch curve by default (full level a few millimetres from each end), with a smooth curve as a setting (decided 2026-11-15: "I Accept. Continue").
- **Sound card:** the Mixtrack's own audio, so a guest setup is one box: master out to the speakers, headphones on the Mixtrack (decided 2026-11-15: "I Accept. Continue").

## 6. NFC discs

**Hardware.** One USB NFC reader on the laptop (the user, verbatim: "we can add an NFC reader (peripheral)"). Writable tags such as NTAG215, inside round printed discs. An ACR1252U-type USB reader with NTAG215 discs (decided 2026-11-15: "I Accept. Continue"), read and written through Windows' smart-card service (PC/SC, built into Windows), which supports the common USB readers with no extra driver install for most. The laptop's built-in NFC (where a laptop has one) can read but usually cannot write, so it is not the target.

**Reader state.** Harvesta looks for a reader at start and whenever a USB device is plugged in. The status strip shows: "NFC ready", "NFC: no reader" or "NFC off". Settings has an on/off switch for NFC (user: "flag if it's enabled or not"). Without a reader, Vinyl mode still works from the crate.

**What a disc holds (decided: option A).**
- On the chip, as standard NDEF records:
  1. a Text record `Artist - Title`, the same format the brother's loader reads, so a disc also works in his tool;
  2. a Harvesta record (MIME type `application/x-harvesta-track`) holding Harvesta's track ID and the track's audio fingerprint.
- In Harvesta's library: the disc's own chip ID (UID) mapped to the track, so the disc keeps working after a file is moved or renamed.

**Finding the track when a disc is placed**, in this order:
1. the chip ID in this laptop's library;
2. the track ID on the chip;
3. the audio fingerprint on the chip (a replaced file of the same recording still matches);
4. artist and title (on another laptop, or if all else fails).

If nothing matches: notice "disc not linked to a track here", and nothing loads. If artist and title match more than one track: notice "more than one track matches", and nothing loads (the brother's `strict` behaviour).

**Loading** follows the deck rule (decided "1a with 1c override"):
- one deck playing: the record goes on the other deck;
- both stopped: deck A first, then alternating;
- both playing: nothing loads; notice "both decks playing: stop one first";
- override: choose the deck first (touch the turntable on screen, or the Mixtrack's LOAD button for that deck), then place the disc within 10 seconds.
- Loading never starts playback. As with a real record, the needle sits at the start and the DJ presses start. (In Jukebox mode, section 8, Harvesta starts it.)
- Repeat guard: the same disc placed again within 15 seconds is ignored (brother's default).

**Linking a disc to a track** (decided: Harvesta handles the basics, Crate the mature features such as printing):
- A track's right-click menu (in any layout, and on a sleeve in the crate) gets **Link disc…**.
- The dialog says "Place a blank or linked disc on the reader". Harvesta writes both records, reads them back to check, and stores the chip ID.
- A disc already linked to another track: Harvesta asks "Disc is linked to *X*. Link it to *Y* instead?" (decided).
- Only the owner links: linking is off in Jukebox mode (decided).
- Lock cards: the brother's `cmd: lock` / `cmd: unlock` cards are kept (decided). User, verbatim: "Link choices, all 3 are ok."

## 7. The crate

Decided: the browser is hidden in Vinyl mode; the user chooses between NFC discs and an on-screen crate of records based on a playlist. **Rec** for the design talk:

- A CRATE button in the status strip opens the crate over the lower third of the screen; it closes again after a load or a tap outside it.
- The crate shows the record sleeves of one chosen playlist, cover art facing out, like flicking through a record box. The playlist is chosen once in Settings > Vinyl mode (default: the first playlist).
- Flick through with a swipe on the touch screen, the mouse wheel, or the Mixtrack's browse knob.
- Tap a sleeve, or drag it onto a turntable. The deck rule from section 6 applies (a drag onto a specific turntable is the override).
- A sleeve whose record is on a deck is drawn half pulled out, so you can see it is in play.
- One playlist, in playlist order, to start (decided 2026-11-15: "I Accept. Continue"). Several playlists (tabs like crate dividers) can come later.

## 8. DJ mode and Jukebox mode

Decided: "guests (anyone) can dj themselves. but a switch on the mode to allow both."
- **DJ** (default): everything is manual, as above.
- **Jukebox:** a placed disc or tapped sleeve queues next. When the playing record has 20 seconds left, Harvesta starts the other deck and crossfades over 10 seconds, then the next queued record loads onto the free deck (decided 2026-11-15: "I Accept. Continue"). Hand controls stay live, so anyone can still take over. Taking over (a hand on a transport, a fader or the crossfader) pauses the automation, so it never fights the person mixing. It resumes when someone presses the Jukebox button again, or by itself when nobody has touched a control for 60 seconds and the playing record reaches its 20-second point, so a party keeps going after a guest walks away (V1+ REQ 2026-11-16, within the decided intent).

## 9. The Mixtrack Pro FX in Vinyl mode

The existing HV-083 mapping stays for every other layout. In Vinyl mode the same controls are re-assigned to match the turntables and the mixer, as below (decided 2026-11-15: "I Accept. Continue"):

| Mixtrack control | In Vinyl mode |
|---|---|
| Jog wheel, top touched | hand on the record: hold and scratch |
| Jog wheel, side ring | nudge the platter (speed up or slow down slightly) |
| Scratch button | on: touch scratches; off: touch only nudges (as today) |
| Pitch fader | pitch slider, ±8 % |
| Pitch bend − / + | nudge (as a DJ pushes the platter edge) |
| Play/Pause | start/stop |
| Cue | lift the arm back to the start of the record (needle back to the lead-in) |
| Sync | 33 |
| Shift + Sync | 45 |
| Gain, Hi, Mid, Lo | TRIM, Hi, Mid, Lo |
| Filter knob | not used (the mixer has no filter) |
| Channel fader, crossfader | LEVEL, crossfader |
| PFL / cue button | CUE |
| Master and cue knobs | master LEVEL, PHONES LEVEL; cue mix = SPLIT CUE |
| Browse knob, Load | flick through the crate; load to that deck (also the override in section 6) |
| Pads | Hot Cue mode only (the cues show as stickers on the record); other pad modes off |
| FX paddles, loop buttons | not used |

The LEDs follow the Vinyl mode state (start/stop lit while turning; 33 and 45 shown on the Sync LED states).

## 10. Performance on the Yoga

The Yoga is the minimum machine (memory: "Yoga is the test laptop"). Gates:
- no late audio callbacks over a 1-hour Vinyl mode run with two decks playing and scratching (the same bar as HV-086);
- screen at 60 frames per second at 1920 × 1080, with the drawing time per frame measured;
- each record drawn in the background and cached, as Vinyl View does (1.5 to 1.9 s first time, 0.01 s cached, in the brother's measurements);
- the photographic layers loaded once into textures; only rotation and small layers change per frame.

## 11. Acceptance tests (draft)

1. Switching to Vinyl applies every setting in section 2; switching back restores all of them exactly.
2. With a reader: a linked disc placed on the reader loads its track onto the right deck by the deck rule, within 1 second, for each of the four deck-rule cases.
3. A disc linked on this laptop still loads after its file is moved; on another laptop it loads by artist and title.
4. Link disc writes, reads back and stores the chip ID; the brother's loader reads the same disc by its Text record.
5. Without a reader, the crate loads tracks by tap and by drag, with the same deck rule.
6. 33/45 and pitch change speed and pitch as on a 1200; the strobe dots stand still at the right pitch settings.
7. Needle drop, hand on the record and backspin work on the touch screen and on the Mixtrack jogs.
8. Every mixer control in section 5 drives its Harvesta function, and the Mixtrack controls drive them as in section 9.
9. Jukebox mode plays a queue of five discs end to end with crossfades and no silence.
10. Section 10's performance gates pass on the Yoga.
11. The user's look check against the approved picture.

12. Each skin passes tests 1 to 10, and switching skins changes only the look.
13. Skin 3 shows its grid, labels, stylus marker, deck numbers, file names and paging arrows as in its reference.

14. Every needle style, colour and orientation draws on each skin, the default is two-tone yellow, and a change shows at once without a record redraw.

15. Backspin, the motor start and brake, picking up and dropping the tone arm, and knob caps turning over a still scale all work in skin 1 (and in any skin that draws a turntable or knobs).

## 12. Status

Fully specified for v1.1 (2026-11-15) for skin 1 and both modes. Skin 3 is the default (for now) and follows the brother's look and its reference picture. Skin 2 is parked while the user designs it outside. Q-A to Q-L were decided by the user ("I Accept. Continue" and "Link choices, all 3 are ok."). The photographic layers are cleared (user, 2026-11-15, verbatim: "visual references have been agreed to as well"); the ledger flag is closed. The remaining **Rec** lines (strobe dots, needle drop by touch and mouse, the crate's CRATE button and flicking) are design details to confirm at the user's look check.
