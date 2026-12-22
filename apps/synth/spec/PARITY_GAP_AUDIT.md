# Combine:Forage vs. Maschine 3 (`3.4.1`) — RE Parity Gap Audit

> **Baseline:** `Combine:Forage` @ `54dddd6` (`39/39` baseline rows `PASS`) → **Verified Complete Parity** @ `1dca025` (`bc39bce`, `e6241ac`; `51 lib + 25 bin = 76/76` tests `PASS`, `0` warnings; `18` parity PNGs visually verified by `parity-verifier`).  
> **Reference Evidence:**
> - Maschine 3 (`3.4.1`) Workspace screenshot (`1909x1035`)
> - Maschine 3 (`3.4.1`) Mixer + FX Rack screenshot (`1913x1019`)
> - NI NWL Stylesheets & Metrics (`Shared/SW/Definitions/Colors.txt`, `Maschine/Definitions/{Colors,Metrics}.txt`, `Maschine/Panels/{Header,BrowserPanel,TopLevel,LeftPanel,SongPanel,IdeaSpace,ParameterArea,PatternEditor,SongGroupPanelShared,Mixer}.txt`, `Maschine/InternalModules/{InternalModuleBasicPanelStyling,InternalModuleControls,InternalModuleMetrics,FX/FXMetrics,FX/EQ,FX/FreqShifter,FX/Reflex}.txt`)

---

## 1. Wave Mapping Legend

- **Wave A (Track 1 — `theme.rs`, `ui/widgets.rs`, `spec/PARITY_GAP_AUDIT.md`):** Exact NI NWL surface/stroke/state/palette/dimension tokens, NI `50px`/`34px` rotary knobs (true 12-o'clock bipolar arc + white needle), `16x7px` grooved white mixer fader thumb, etched separators, `#2B2B2B` card preset bar, and clean-room Maschine 3 vector icon set.
- **Wave B (Panel & Chrome Parity — `ui/header.rs`, `ui/browser.rs`, `ui/arranger.rs`, `ui/pattern.rs`, `ui/mixer.rs`, `ui/mod.rs`):** Apply Wave A tokens/widgets/metrics across all views at both `1909x1035`/`1913x1019` and `1500x930`/`1210x758`/`1129x631` presets.
- **Wave C (Functional & Interactive Parity — `model.rs`, `fx_dsp.rs`, `forage_audio.rs`, `ui/*.rs`):** Parameter Area (`140px`/`192px`) 8-knob macro/plugin pages, Mixer I/O & MIDI routing popups, Pattern tools (Erase/Slice/MIDI+Audio drag), Sampling view, and full Sound/Group mute-state parity.

---

## 2. Visual & Structural Gaps by Area

### 2.1 Theme Tokens, Surfaces & Palettes (`apps/synth/src/theme.rs`)

| ID | Maschine 3 (`3.4.1`) NWL Spec | Current `Combine:Forage` (`54dddd6`) | Wave |
|---|---|---|---|
| `GAP-THM-01` | `$colorSurface05 = rgb(33,33,33)` (`#212121`) used for Parameter Area, IdeaSpace cells/footers, Group/Sound columns, Mixer channel containers | Missing `SURFACE_05`; panels fall back to `#181818` (`SURFACE_00`) or `#262626` (`SURFACE_01`) | **Wave A** (token added) / **Wave B** (apply) |
| `GAP-THM-02` | `$colorTextEditBackground = rgb(24,24,24)` (`#181818`); `$colorStrokeSubLight/LowLight/MediumLight` (`alpha 20/40/92`); `$colorStateHoveredLight/ActiveLight/PressedLight` (`alpha 20/40/82`); `PE_SHADE_END = rgba(0,0,0,80)` | Missing NWL stroke/state alpha constants and `PE_SHADE_END` (pattern out-of-range uses opaque `#131313`) | **Wave A** (tokens added) / **Wave B** (apply) |
| `GAP-THM-03` | Palettes `1` (bright), `4` (`PALETTE_MUTE`, idx 16 = `rgb(255,255,255)`), `17` (20% `$colorSurface00`), `24` (`PALETTE_DIM_FILL`, 65% `$colorSurface00`), `27` (Lightguide) | `PALETTE_MUTE[16]` was `(180,180,180)`; Palettes `17`, `24`, and `27` absent | **Wave A** (palettes added) / **Wave B** (apply) |
| `GAP-THM-04` | `MIXER_STRIP_W = 72.0` (`Bar.ChannelBackground`), `IDEA_COL_W = 99.0` (`IdeaSpace.txt`), `PARAM_AREA_H_NORMAL = 140.0`, `PARAM_AREA_H_MAX = 192.0`, `PARAM_COL_W = 70.0`, `PARAM_COL_GAP = 13.0`, `FX_MODULE_W_{236,316,396,474,633}` | `MIXER_STRIP_W` was `71.0`; `PARAM_AREA_*` and `FX_MODULE_W_{236,396,474}` missing; `arranger.rs` hardcodes `col_w = 104.0` | **Wave A** (constants added) / **Wave B** (apply) |

### 2.2 Vector Widgets, Knobs, Faders & Icons (`apps/synth/src/ui/widgets.rs`)

| ID | Maschine 3 (`3.4.1`) NWL / Screenshot Spec | Current `Combine:Forage` (`54dddd6`) | Wave |
|---|---|---|---|
| `GAP-WDG-01` | `50px` BigKnob / `34px` SmallKnob: `#111111` 270° track, `#181818` recessed cap, `#343434` rim, `#FA7242` / palette outer arc, **true 12-o'clock bipolar arc**, crisp white radial needle | `rotary_knob_at` used `#161616`/`#363636` double track, `#1E1E1E` cap, `#303030` rim, `CONTENT_MED` unhovered tick | **Wave A** (`draw_maschine_knob`, `KnobSize`) |
| `GAP-WDG-02` | Mixer fader handle (`MIX_MTR_Handle.png`): grooved metallic white cap (`16x7px`, `#EBEBEB` body, `#2A2A2A` center groove, `1px` drop shadow) | Flat `14x6px` (`mixer.rs:375`) or `16x6px` (`mixer.rs:546`) `SURFACE_KEY` rectangle with no groove or shadow | **Wave A** (`draw_mixer_fader_thumb`) / **Wave B** (wire in `mixer.rs`) |
| `GAP-WDG-03` | FX / Parameter card preset header (`#2B2B2B`, dark bottom seam, preset name + search icon) & etched 2px separators | Inline `SURFACE_01`/`SURFACE_02` rect in `mixer.rs:664`; single `1px` flat lines | **Wave A** (`draw_card_preset_bar`, `draw_etched_vsep/hsep`) / **Wave B** |
| `GAP-WDG-04` | Maschine 3 header/rail/tool icons: 3-book Browser toggle, 3-slider Mixer toggle, Follow arrow+dots, SongClip/IdeasMatrix, ChannelTile, Plug, SamplingWave, PadMatrix4x4, PianoKeys, DragAudio/DragMidi, Pencil/Eraser/Slice, QuickBrowse, UndockWindow, 7 Browser categories, CrateCube, UserIcon | BrowserToggle drew sidebar+lines instead of books; missing `ChannelTile`, `DragAudio`, `DragMidi`, `EraserTool`, `SliceScissors`, `UndockWindow`, `CrateCube`; `CatFx` used text font instead of crisp vector strokes | **Wave A** (all icons implemented) / **Wave B** (wire in `ui/*.rs`) |

### 2.3 Shell & Main Header (`apps/synth/src/ui/mod.rs`, `apps/synth/src/ui/header.rs`)

| ID | Maschine 3 (`3.4.1`) Spec | Current `Combine:Forage` (`54dddd6`) | Wave |
|---|---|---|---|
| `GAP-SHL-01` | Header bar height `33px` (`HDR_FE_MainBackground.png` = `800x33`), flat `#181818` (`HEADER_GRAD_TOP/BOT`) with `1px` `#000000` bottom rule | `HEADER_HEIGHT = 42.0` (`theme.rs:140`), filled with lighter `SURFACE_01` (`#262626`) + `#303030` top hairline | **Wave B** |
| `GAP-SHL-02` | Transport order in `media_1797890839297_defbf842.png`: `Rewind`, `Play`, `Restart`, `Record`, `Loop` (5 icons) + recessed dark display pill (`LINK | Metronome | 120.00 BPM | 0.0 % SWING | 4 / 4 SIG | Scene 3 | Follow | 1/16 SYNC | MIDI KB`) | Present in `header.rs`, but `FollowPlay` icon is green instead of muted/bright white/orange, `Scene 3` color label uses `PALETTE_1` without top bar accent, and `Master` meter thumb in right pill is `4x16px` grey block instead of grooved white cap | **Wave B** |
| `GAP-SHL-03` | Left cluster: `MASCHINE` / `FORAGE` wordmark (`< 1299px` collapses to compact picto), etched separator, `...` menu, `BrowserBooks`, `MixerSliders` (and subtle `1px` etched divider) | `BrowserToggle` & `MixerToggle` need Wave A `BrowserBooks` / `MixerSliders` styling and `#181818` header surface | **Wave B** |

### 2.4 Browser Panel (`apps/synth/src/ui/browser.rs`)

| ID | Maschine 3 (`3.4.1`) Spec | Current `Combine:Forage` (`54dddd6`) | Wave |
|---|---|---|---|
| `GAP-BRW-01` | `Library | Files` tabs (`32px`); Combine extends with `Crate` (`CrateCube` + label). Active tab crisp white underline (`2px`) flush with tab baseline | `Library | Files | Crate` works, underline floats 2px above `BLACK` rule; `Crate` is text-only without `CrateCube` icon | **Wave B** |
| `GAP-BRW-02` | Category row (`48px` height, `BrowserPanel.txt:190`): 7 icons spaced on left + User toggle right-aligned with `outer-margin-left: 24` | `44px` height (`browser.rs:117`), `FX` category icon previously raster-text-based (fixed in Wave A) | **Wave B** |
| `GAP-BRW-03` | Product banner (`47px` height, `BrowserPanel.txt:347`): `All Groups` (`18px` Regular) + Eye/Info icon; `TYPES` block with clean borderless text tags (`Kits  Loops  MIDI Ext.  Multi FX`) and no pill boxes unless hovered/selected | `44px` banner height (`browser.rs:167`), `TYPES` chips use pill boxes even when unselected vs NI's clean text links (`browser.rs:272-286`) | **Wave B** |
| `GAP-BRW-04` | QuickSearch bar (`BRWS_QuickSearch_BG.png`): subtle dark search field with magnifier left, `x` clear & `*` star outside/right (`30px` row), `24px` result rows with `BRWS_SHADOW_ResultListBottom` gradient fade, and `28px` footer (`Loop | Speaker | Slider | + Routing | + Patterns | i | Edit`) | `22px` result rows (`browser.rs:513`), opaque `rgba(12,12,12,140)` rectangle for bottom shadow (`browser.rs:610`), `vol_r` slider uses circle dot instead of NI `SLIDER_BRWS_Grip` rectangular grip | **Wave B** |
| `GAP-BRW-05` | `Files` tab (`media_1797890974012_a64a6d09.png`): drive shortcuts (`C:  Desktop  nosta`), dark breadcrumb bar (`^  Workspace > C: > Users > nosta >`), crisp folder icons, bottom `i` info button | Has `C:  Workspace  + To Library`, breadcrumb bar & folder rows (`browser.rs:615-755`); needs NI `#212121` breadcrumb styling & `User` shortcut | **Wave B** |

### 2.5 Song / Ideas Arranger & Parameter / Slot Area (`apps/synth/src/ui/arranger.rs`)

| ID | Maschine 3 (`3.4.1`) Spec | Current `Combine:Forage` (`54dddd6`) | Wave |
|---|---|---|---|
| `GAP-ARR-01` | Left vertical rail (`32px`, `LeftPanel.txt:20`) on `#212121` (`SURFACE_05`) with `Ideas` / `Arranger` icons; Scene header (`32px`) with `99px` tabs (`IDEA_COL_W`), `27px` `+` button, `3px` colored focus underline (`IdeaSpace.txt:135`) | Rail is `26px` on `SURFACE_00` (`arranger.rs:23`); Scene columns are `104px` (`arranger.rs:71`); active scene has top bar instead of Maschine 3's bottom `3px` colored line / full fill | **Wave B** |
| `GAP-ARR-02` | IdeaSpace matrix: `99px` columns, `24px` cell height (`IdeaSpace.txt:216`), empty cells have `#212121` (`SURFACE_05`) inset borders (`IS_BTN_PatternCellEmpty.png`), filled active cell (`Pattern 1`) has bright `PALETTE_1` fill + white inner top highlight & dark text; unassigned/muted cells use `PALETTE_DIM_FILL` / `PALETTE_MUTE` | Columns `104px`, cells `22px` (`arranger.rs:131`), empty cells completely blank unless hovered, unfocused patterns use `PALETTE_MUTE` | **Wave B** |
| `GAP-ARR-03` | IdeaSpace Group footer (`56px` height, `IdeaSpace.txt:407`): `A1` active full `PALETTE_1[1]` fill with dark text; `B1/C1/D1` on `#212121` (`SURFACE_05`) with `PALETTE_1` (or `PALETTE_MUTE` when muted) ID label + white group name + `4px` progress bar (`m_progress`) | Footer `42px` (`arranger.rs:118`), `SURFACE_01` (`#262626`) instead of `SURFACE_05`, missing 8-segment group progress bar (`m_progress`) and `A1/B1/C1/D1` mute badge button | **Wave B** |
| `GAP-ARR-04` | **Parameter Area / Middle Strip (`ParameterArea.txt`)**: `140px` normal / `192px` maximized (`PARAM_AREA_H_NORMAL/MAX`), `32px` left rail (`ChannelTile`, `PlugInPlug`, bottom expand chevron), `163px` slot column (`MASTER | GROUP | SOUND`, title + `QuickBrowse`, `24px` slot list + `+`), right side **8-column macro/plugin parameter knobs (`70px` col + `13px` gap, page tabs + `< > +` + `UndockWindow`)** | Currently a `82px` flat `SLOT_STRIP_H` (`arranger.rs:380`) showing only horizontal slot chips — **no knob parameter editor in Workspace view**! | **Wave B** (layout + 140/192px toggle + slot list) & **Wave C** (live macro/plugin 8-knob pages in Workspace) |

### 2.6 Group / Pattern Editor & Modulation Lane (`apps/synth/src/ui/pattern.rs`)

| ID | Maschine 3 (`3.4.1`) Spec | Current `Combine:Forage` (`54dddd6`) | Wave |
|---|---|---|---|
| `GAP-PAT-01` | Left rail (`32px`, `LeftPanel.txt:19`) with `PadGrid`, `PianoKeys`, separator, `SamplingWave`, bottom expand chevron; `163px` `m_pColumnsManager` on `#212121` (`SURFACE_05`) | Rail is `24px` (`pattern.rs:53`) on `#181818`, shows `IdeasGrid / MenuDots / Waveform` instead of `PadGrid / PianoKeys / SamplingWave`; Sound rows on `#181818` instead of `SGPS_BG_ListItem` `#212121` | **Wave B** |
| `GAP-PAT-02` | Sound list rows (`24px`, `SongGroupPanelShared.txt:144`): `[1..16 number box] [4px colored bite] [Sound name] [2x16px mini stereo meter]`; focused sound highlights number box in `PALETTE_1` with dark text, row background `#282828`, white name, and `4px` horizontal group dividers (`color-separator`) | Row has number + `2px` left line + name + sample dot (`pattern.rs:179-222`); missing `4px` colored `m_pBite` bar, per-sound `2x16px` mini level meter, and 4-sound group separator accent | **Wave B** & **Wave C** (per-sound level telemetry wiring) |
| `GAP-PAT-03` | Pattern Editor Header (`39px`, `PatternEditor.txt:52`): Pattern name (`Pattern 1`), `Start: 1:1:1`, `Length: Auto`, plus **MIDI Drag (`DragMidi`) and Audio Drag (`DragAudio`) buttons** on right (`PatternEditor.txt:273-293`) | Missing `DragMidi` and `DragAudio` icon buttons on right of pattern header (`pattern.rs:312-342`) | **Wave B** (buttons) & **Wave C** (drag-export WAV/MIDI) |
| `GAP-PAT-04` | Pattern Grid (`PatternEditor.txt:424`): out-of-range shading `PE_SHADE_END = rgba(0,0,0,80)` over inactive bar lines (`#4B4B4B/#2A2A2A/#1C1C1C`); active range uses `#8A8A8A` bar / `#484848` beat / `#212121` step; Piano keyboard strip (`media_1797890839297_defbf842.png`) uses **tan/amber-tinted keys (`#A87A5E` / `#2A201A`) with octave numbers `5, 4, 3, 2, 1`** and active notes in `PALETTE_1` | Active grid lines are too dim (`#363636`/`#252525`); out-of-range uses opaque `#131313` instead of `PE_SHADE_END` overlay; lacks note resize handles and velocity opacity ramp refinements | **Wave B** |
| `GAP-PAT-05` | Bottom Sound/Pattern Footer (`SongGroupPanelShared.txt:368`): Grid toggle, `# 1/16` snap, `PencilTool`, `EraserTool`, `SliceScissors`/Select tools, and `Velocity` modulation lane (`min-height: 61`, `7px` splitter) | Has `# 1/16` + `Pencil` only (`pattern.rs:284-309`); missing grid/eraser/select buttons and modulation automation point editing | **Wave B** (icons) & **Wave C** (erase/mod curve tools) |

### 2.7 Mixer & Horizontal FX Module Rack (`apps/synth/src/ui/mixer.rs`)

| ID | Maschine 3 (`3.4.1`) Spec | Current `Combine:Forage` (`54dddd6`) | Wave |
|---|---|---|---|
| `GAP-MIX-01` | Group header strip (`40px`, `Mixer.txt:162`): `104px` tabs on `#212121` (`SURFACE_05`) with `A1` active full `PALETTE_1[1]` fill; `B1/C1/D1` on `#212121`; `88px` `Master` cue header on right (`Mixer.txt:233`) | Unfocused tabs use `SURFACE_01` (`#262626`, `mixer.rs:85`) instead of `#212121` (`SURFACE_05`) | **Wave B** |
| `GAP-MIX-02` | `72px` Sound strips (`MIXER_STRIP_W = 72.0`) on `#212121` (`SURFACE_05`), `3px` colored `m_pHeadBodySplitter`, `IO` (`› AUDIO IN` / `All | MIDI IN`), `Plugin Slots` (`• Freq..ifter`, `• Reflex`, `• EQ`, `+`) with highlighted focus slot, **horizontal Pan slider bar above fader** (`MIX_BG_PanDragger.png`, `Mixer.txt:1509`), `-inf` readout, `10 0 10 20 30 ∞` scale, grooved `16x7px` white fader thumb (`draw_mixer_fader_thumb`), `Mute` + Headphone Solo, `GROUP` badge, `AUX 1` + `AUX 2` mini knobs, `MIDI OUT 1..16` | Width `71px` on `#181818` (`mixer.rs:230`); **missing horizontal Pan slider above fader**; fader thumb is flat `14x6px` (`mixer.rs:375`) instead of `16x7px` grooved cap; active sound strip background lacks `$colorMixerChannelSelected` subtle tint (`rgba(255,255,255,20)`); Group summary strip on right omits `1px` `A1 Group A1` inner channel box shadow (`MIX_SHADOW_Master.png`) | **Wave B** (visuals + pan slider + grooved thumb) & **Wave C** (Audio/MIDI routing popups & Aux bus DSP) |
| `GAP-MIX-03` | FX Rack (`FXMetrics.txt`, `InternalModuleBasicPanelStyling.txt`): `#2B2B2B` `26px` preset bar (`draw_card_preset_bar`), `200px` module body on `#212121` (`SURFACE_05`) with `1px` outer black border + subtle top bevel, `50px` BigKnob / `34px` SmallKnob (`draw_maschine_knob`), **true 12-o'clock bipolar arcs on EQ `Gain` (`OutputGain`, `LowGain`, `Mid1Gain`, `Mid2Gain`, `HighGain`)**, etched section separators in `EQ` (`89, 192, 351, 510` in `EQ.txt:149-171`), and crisp `316px`/`633px` spacing | Card body uses `#1E1E1E` (`mixer.rs:730`) instead of `#212121` (`SURFACE_05`); preset bar uses `SURFACE_01` instead of `#2B2B2B`; EQ separator 3 in `mixer.rs:865` is at `480.0` instead of `EQ.txt:169`'s `510.0` (`HIGH` section) | **Wave B** (use `draw_card_preset_bar`, `SURFACE_05`, `draw_maschine_knob`, `draw_etched_vsep`, and align `EQ` separator X=`510.0`) |

### 2.8 Project Defaults & Functional Parity (`apps/synth/src/model.rs`, `fx_dsp.rs`, `forage_audio.rs`)

| ID | Maschine 3 (`3.4.1`) Reference State | Current `Combine:Forage` (`54dddd6`) | Wave |
|---|---|---|---|
| `GAP-FNC-01` | Default Group colors in `media_1797890839297_defbf842.png`: `A1` Orange (`idx 1`), `B1` Yellow (`idx 3`, muted `(132,117,25)`), `C1` Lime (`idx 5`, muted `(90,133,25)`), `D1` Mint (`idx 7`); Scenes: `Scene 1` Yellow (`idx 4`), `Scene 2` Lime (`idx 5`), `Scene 3` Green (`idx 6`) | `model.rs:466-491` sets `B1` to `idx 2` (Light Orange) and `Scene 1` to `idx 1` (Orange) | **Wave B / Wave C** |
| `GAP-FNC-02` | Workspace Parameter Area shows live knobs for active Sound/Group/Master plugin or Macro controls (`140px` / `192px` height) without switching to Mixer view | Parameter editing currently requires switching to Mixer view (`MainView::Mixer`) | **Wave C** |
| `GAP-FNC-03` | Mixer I/O routing (`AUDIO IN`, `MIDI IN`, `GROUP`/`MASTER`, `MIDI OUT`), Aux 1/2 send buses, and per-sound Pan DSP | Mixer `AUDIO IN`/`MIDI IN`/`GROUP`/`AUX` fields are display/state only or partial | **Wave C** |

---

## 3. Summary Checklist for `STATUS.md` Integration

| Wave | Scope | Target Files | Verification Gate |
|---|---|---|---|
| **Wave A** | NWL surface/stroke/state/palette/metric tokens + `50px`/`34px` knobs + `16x7px` grooved fader thumb + etched separators + `#2B2B2B` card preset bar + full Maschine 3 vector icon set + this audit | `apps/synth/src/theme.rs`, `apps/synth/src/ui/widgets.rs`, `apps/synth/spec/PARITY_GAP_AUDIT.md` | **VERIFIED (`1dca025`)** — `cargo test --release --offline -p combine-synth` `76/76` (`51 lib + 25 bin`, `0` warnings) |
| **Wave B** | Pixel-parity UI adoption across Header (`33px`, `#181818`), Browser (`TYPES` links, `47px` banner, `24px` rows, shadow fade, `CrateCube`), IdeaSpace (`99px` cols, `#212121` cells, `56px` Group footer), Pattern (`32px` rail, `m_pBite`, `PE_SHADE_END`, `DragMidi`/`DragAudio`, `Eraser`/`Slice`), Mixer (`72px` `#212121` strips, Pan slider, grooved thumb, EQ `x=510` sep, `#2B2B2B` preset bar) | `apps/synth/src/ui/{mod,header,browser,arranger,pattern,mixer}.rs` | **VERIFIED (`1dca025`)** — `18` parity screenshots across `1909x1035`, `1913x1019`, `1500x930`, `1210x758`, `1129x631`, and all `--shot-state` views inspected with `0` visual defects |
| **Wave C** | Interactive Workspace Parameter Area (`140px`/`192px`), Mixer Pan/Aux/Routing DSP, Pattern Erase/Slice/Drag export, Group mute states & default palette indices, plus post-audit fixes (`bc39bce` vertical `Preferences`/`Export`/`About` layouts + `140px` slot `+` + toggle pills + interactive assignment strip; `e6241ac` Sampling Zone `C2..C6` keyboard parity, Pad Matrix label fitting, Mixer horizontal overflow scrollbar) | `apps/synth/src/{model,fx_dsp,forage_audio}.rs`, `apps/synth/src/ui/*.rs` | **VERIFIED (`1dca025`)** — `76/76` tests + `ui-ux-harness` `45/45` + `suite-integration-test` `exit 0` + `yoga-hardware-gate -Run100kMeasure` `failures=0` + `build-installer -DryRun` `9/9` |
