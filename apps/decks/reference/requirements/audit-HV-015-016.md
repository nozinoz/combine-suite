# HV-015 / HV-016: Preferences > Decks Layout and Mixer, option by option (5 Nov 2026)

How this was made: the Traktor Pro 4 manual (`reference/manuals/Traktor-Pro-4-Manual-English.txt`, "M" = line) against Harvesta's code, with every option traced from the Preferences page to what the main screen and the engine read. **Not yet checked side by side with the running Traktor** (that is HV-017's evidence step). The manual is Traktor 4. Where it is silent, the row says so.

Verdicts: SAME · DOES NOTHING · DIFFERENT · DELAYED · NOT SAVED.

## Summary: what is wrong

**Decks Layout (HV-015)**

1. **4 decks only in the Extended layout.** Harvesta allows 4 decks only in the Extended *screen layout*. Deck size plays no part. Essential, Browser and Preparation offer 1 or 2 decks; Mixer and Parallel offer 2 (`layouts.rs:23-34`). That is why "Show Deck C & D" cannot be chosen: the layout named Essential has no 4. It is easy to confuse with the deck *size* also called Essential. The manual ties 4 decks to no layout, and says Parallel "also works for mixing with four decks" (M408).
2. **Show Deck C & D is a combo, not a checkbox.** Harvesta has a "Decks: 1 / 2 / 4" combo instead. Hidden C and D are always muted. Traktor keeps a hidden Live Input deck live (M6902).
3. **Only some options belong to a layout.** Deck sizes, deck count, mixer layout and global section belong to the active Personal Layout. Tempo fader, grid mode, markers, cover art and phase meter are global, so switching layouts doesn't change them. The manual says every change on this page is saved per layout (M5011). This is the likely cause of "does not configure in the same way" and "only later".
4. **Placeholders with nothing behind them:** Deck Flavor (fixed "Track Deck"), Platter/Scope, 3 of the 4 waveform colour modes, and the Overview Stripe visibility rows.
5. **Size C & D does nothing** unless the layout is Extended with 4 decks.
6. **Two sizes are missing:** the deck sizes Parallel Slim and Parallel Full (M443).
7. **Deck B is not muted** when the deck count is 1.

**Mixer (HV-016)**

1. **The layout overrides the Mixer Layout ticks.**
   - In Extended, "EQ + Fader" and "Crossfader" do nothing.
   - Only Mixer and Parallel draw a crossfader.
   - Browser, Essential and Preparation draw no mixer at all (`app.rs:52-59`, `ui_main.rs:538`).
2. **The three Mixer Layout ticks are stored per Personal Layout.**
   - Switching layouts flips them without saying so.
   - At start, the active layout can change without its ticks being applied (`ui_master.rs:238-242`), so one layout's ticks can show under another.
3. **External mode hides controls; Traktor deactivates them** (M1529-1531). In External mixing, the faders, crossfader, cue, PAN, AUX and phones knobs disappear and the main screen reflows.
4. **The crossfader curve (Smooth/Sharp) is never saved.** It returns to Smooth at every start.
5. **Autogain applies only when a track is next loaded.** Ticking it does nothing to decks already loaded.
6. **⚠ Any Preferences change restarts the audio stream when Output Routing is "Device"** (`ui_settings.rs:334-339`). Ticking a Mixer box mid-set can drop the sound for a moment. Fix this whatever the rest of the list decides.
7. **A hidden crossfader still shapes the sound.** Its position, side assignments and curve stay in force, with no control on screen to reset them.
8. **Missing:** External > "Apply Headroom to Channel Meters" (M7160).
9. **Names differ, on purpose:** "4-Band" (Traktor: Xone EQ), "Mellow" (Xone filter), "Maximizer" (Ozone).

## Decks Layout page, option by option

Every control writes in the same frame and triggers a save. No value is lost at restart. Code: `page_decks`, `ui_settings.rs:910-1009`.

| Option | Traktor Pro 4 | Harvesta | Verdict |
|---|---|---|---|
| Deck Flavor > A–D | Track, Remix, Stem or Live Input per deck (M6893) | A fixed "Track Deck" box with no setting behind it (`ui_settings.rs:913`) | DOES NOTHING |
| Deck Layout > Decks (in place of Show Deck C & D) | Shows or hides C and D; hidden decks are muted except Live Input (M6902); applies at once | `prefs.decks` → `shown_decks = clamp_decks(...)` → `four_decks`; C and D muted when off. Immediate and saved, but **4 is offered only in Extended** (`layouts.rs:23-34`) | DIFFERENT |
| Deck Layout > Size A & B | Micro, Small, Essential, Full, Advanced; saved per layout (M437, M6898) | `prefs.deck_sizes[layout][0]`. Immediate and saved per layout | SAME for these 5; Parallel Slim and Full missing |
| Deck Layout > Size C & D | Same sizes for the lower pair | Read only in Extended with 4 decks (`ui_main.rs:570`) | DOES NOTHING elsewhere |
| Tempo Fader > A–D | Which decks show a tempo fader (M6905) | `prefs.tempo_fader[d]` (`ui_deck.rs:494`). Immediate and saved, but global, not per layout | SAME (not per layout) |
| Platter / Scope | Minimized, Platter, Scope or Off, with Traktor Scratch only (M6912) | Static text "Off" | DOES NOTHING (deliberate) |
| Waveform > Grid Mode | Full, Dim, Ticks, Invisible (M6920) | `prefs.grid_mode` → `wave.rs:202-225`. Immediate and saved, global | SAME |
| Waveform > Grid Edit Contrast | Not on the manual's page | Only on an Advanced deck with the Grid tab open | DOES NOTHING elsewhere |
| Waveform > Grid Markers reset Downbeat | Not on the manual's page | `wave.rs:200`. Immediate and saved | SAME (extra) |
| Waveform > Show Minute Markers | Minute markers in the stripes (M6921) | `wave.rs:358-365`. Immediate and saved | SAME |
| Waveform > Show Bar Markers | Bar markers in the waveforms (M6922) | `wave.rs:204-225`; with Grid Mode Invisible, short ticks still draw | SAME (one edge case) |
| Waveform > Color Mode | Ultraviolet, Infrared, X-Ray, Spectrum (M6923) | Spectrum only; the other 3 are greyed | DOES NOTHING for 3 of 4 |
| Overview Stripe > Cue Point / Grid Marker Visibility | Not on the manual's page | Greyed, fixed to "Always" | DOES NOTHING |
| Deck Header > Show Cover Art | Cover icon in the headers (M6927) | `ui_deck.rs:664` (Small, Full, Advanced). Immediate and saved, global | SAME |
| Deck Header > Show Phase Meter | Phase meters in the decks (M6928) | `ui_deck.rs:566`. Immediate and saved | SAME |

**In the manual, missing from Harvesta:**
- Deck flavours Remix, Stem and Live Input
- a Show Deck C & D checkbox, with the Live Input exception
- Platter/Scope choices
- 3 waveform colour modes
- the Parallel Slim and Full deck sizes

## Mixer page, option by option

Every control reaches the engine and the audio thread in the same frame, through `link.push` (`rt.rs`). The page never greys anything. Code: `page_mixer`, `ui_prefs2.rs:16-190`.

| Option | Traktor Pro 4 | Harvesta | Verdict |
|---|---|---|---|
| EQ Type | The internal mixer's EQ model; the 4-band type adds a MID LO band (M7042-7059) | `eng.eq_type`. Live and saved. Extended draws no EQ | SAME ("Xone" named "4-Band") |
| Filter Type | Ladder, Xone or Z for the Mixer FX filter (M7062) | `eng.filter_type`. Live and saved | SAME ("Xone" named "Mellow") |
| Match to connected NI hardware mixers | Not in this manual | Always disabled | DOES NOTHING (by design) |
| Mixer FX Slot 1–4 | Pre-selects each channel's Mixer FX (M7072) | `eng.fx.mixer_slots`. Live and saved | SAME (offers more effects) |
| Auto Crossfade Time | Length of the auto crossfade | `eng.auto_fade_secs`. Live and saved | SAME |
| Crossfader Smooth/Sharp | Crossfader curve | `eng.xf_curve`. Live, **not saved** | NOT SAVED |
| Crossfader Side | Not on this page (set on the main screen, M1593) | Same field as the main-screen assign buttons. Saved | SAME (extra) |
| Mixer Layout > EQ + Fader | Shows or hides EQs and channel faders (M7084) | Drawn only if not Extended, the tick is on, and internal mixing (or External with EQ+GAIN on). Per layout | DIFFERENT |
| Mixer Layout > Filter + Key + Gain + Cue + Balance | Shows or hides those five (M7085) | Works on Mixer and Parallel with internal mixing. Hidden in External; PAN needs the Advanced panel | SAME internal / DIFFERENT External |
| Mixer Layout > Crossfader | Shows or hides the crossfader (M7088) | Only in Mixer and Parallel with internal mixing. The same row holds assign, auto-fade, PHONES, AUX and CURVE, which all vanish with it | DIFFERENT |
| Internal > Enable Autogain | Automatic gain on incoming audio (M7094) | Applied only at track load | DELAYED |
| Internal > Limiter Enabled | Same switch as the LIMITER/BOOST label (M7097) | `eng.limiter_on`; the label toggles the same field. Saved | SAME |
| Internal > Limiter/Boost Type | Classic, Transparent, Ozone (M7101) | `eng.limiter_type`. Saved | SAME ("Ozone" named "Maximizer") |
| Internal > Headroom | None to −12 dB (M7110) | `eng.headroom_db`. Saved | SAME |
| Internal > Apply Headroom to Channel Meters | Meters show the headroom (M7115) | `eng.headroom_meters`. Saved | SAME |
| External > Enable Master Volume Control | MAIN knob scales every deck output (M7126) | `ext.master_vol`. Saved | SAME |
| External > Enable EQ + GAIN | EQ and GAIN in the channels (M7130) | Same sound; controls hidden rather than deactivated | DIFFERENT on screen |
| External > Enable Mixer FX | Mixer FX on (M7134) | Same sound; the block is hidden when off | DIFFERENT on screen |
| External > Enable Autogain | As internal (M7137) | Live when EQ+GAIN is off; at load only when it is on | SAME / DELAYED |
| External > Limiter/Boost Type, Limiter Enabled, Headroom | M7140-7155 | Per-deck limiters and gain. Saved | SAME |
| External > Apply Headroom to Channel Meters | M7160 | **missing** | — |

## Proposed fixes (for the user to confirm through Reqs)

- **D1. Deck count:** Show Deck C & D works in every layout the way the manual describes, including Parallel. Where a layout draws no C/D row yet, we either draw it or say plainly that this layout shows 2 decks. **Needs a decision**, ideally checked against Traktor on the laptop.
- **D2. Per layout:** the whole Decks Layout page is saved per layout, as M5011 says.
- **D3. Placeholders:** each placeholder control is either made to work or removed. Deck Flavor and Color Mode are larger jobs; Platter/Scope stays off on purpose. **Needs a decision.**
- **M1. Mixer Layout ticks:** they work in Extended too, and the page says when a layout draws no mixer.
- **M2. External mode:** controls are deactivated (greyed) rather than hidden, so the screen does not reflow.
- **M3. Crossfader curve:** saved.
- **M4. Autogain:** applied to loaded decks when ticked. Traktor's own behaviour to be checked on the laptop.
- **M5. Audio restart:** a Preferences change no longer restarts the audio stream unless the audio device or routing actually changed. Recommended now, whatever else is chosen.
- **M6. Missing option:** add External > Apply Headroom to Channel Meters.
