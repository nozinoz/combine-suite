# Mixxx extensibility study (for Harvesta 1.3 and 1.4)

Date: 2026-11-18. Method: public web pages only (wiki, manual, news, bug tracker). No repo clone, no source files read. Source file paths in the Mixxx repo were NOT opened, so where a path is given it comes from a web page, not from reading code.

## Summary

1. Mixxx skins are plain folders (skin.xml + PNG + QSS) dropped into a user `skins` folder; they bind widgets to named controls like `[Channel1],play`. A skin can set the deck count, but cannot add new kinds of widget or new controls.
2. Controller mappings are XML plus JavaScript (QJSEngine) with a helper library (Components JS); they live in a user `controllers` folder. I found no sandbox description, so treat "no sandbox" as unverified.
3. Effects: built-in effects plus LV2 plugins (enabled on Linux/macOS in 2.2; Windows status unverified). Users can arrange chains and parameters, not write new built-in effects without rebuilding.
4. Decks: the deck, sampler, mic and aux types are fixed in code; a skin or script can only change how many exist.
5. There is no add-on package manager or version gate for skins: sharing is by forum post and zip. Pain points are skins breaking when controls are renamed, and scripts hanging the GUI. A new QML UI (Mixxx 3.0, experimental) is replacing the XML skin system.

---

## 1. Skins

**Format (legacy).** A skin is a folder with PNG images, a `skin.xml`, other XML template files and a QSS style file. A manifest block holds title, author, version, license, language and `<attributes>` that set controls on load. Source: https://github.com/mixxxdj/mixxx/wiki/Creating-Skins

```xml
<skin>
  <manifest>...</manifest>
  <Style src="skin:style.qss"/>
  <WidgetGroup>...</WidgetGroup>
</skin>
```

**Where user skins live.** A `skins` folder in the Mixxx settings folder: Linux `~/.mixxx/`, Windows `%LOCALAPPDATA%\Mixxx\`. Bundled skins sit in the install resource folder; the wiki says to copy one rather than edit it, since updates overwrite it. Same source. Install steps seen in a search result of the same wiki: close Mixxx, copy the folder in, restart, pick it in Preferences > Interface.

**What a skin can change.** Layout (WidgetGroup, Splitter, WidgetStack, SizeAwareStack, size policies, pixel positions), waveform (`Visual`), overview, spinny, VU meters, labels, track properties, knobs, sliders, push buttons, library, combo box, battery. Styling uses Qt style sheets (QSS). SVG is limited to the static parts of SVG 1.2 Tiny (no scripts, no blur). Deck count: the manifest attribute `[Master],num_decks` set to 4 enables decks 3 and 4; samplers and preview decks work the same way. Since 2.4 the control is `[App],num_decks` (the old name is deprecated). Sources: Creating-Skins page above; https://manual.mixxx.org/2.5/en/chapters/appendix/mixxx_controls

**What a skin cannot change.** From the widget list, a skin picks from a fixed set of widget types compiled into Mixxx. No page I read describes a way for a skin to add a new widget type, new logic or a new control (inference from the documented tag set; I did not find a statement either way). The Mixxx wiki itself calls its skin docs outdated in places.

**Binding.** A `<Connection>` with `<ConfigKey>[Channel1],play</ConfigKey>` ties a widget to a control. Options: `<EmitOnDownPress>`, `<ButtonState>`, `<BindProperty>` (e.g. `visible`, `highlight`) and `<Transform>` (Invert, Not, Add, IsEqual). A control is identified by group plus key, e.g. `[Channel1]` + `volume`. `[ChannelN]` means deck N. Sources: Creating-Skins; mixxx_controls manual page. Controls are versioned in the manual with "New in / Changed in / Deprecated / Removed" notes, so they are documented but not frozen.

```xml
<Label><Text>Hello</Text>
  <Connection><ConfigKey>[Foo],show</ConfigKey><BindProperty>visible</BindProperty></Connection>
</Label>
```

**CDJ-3000-style community skins.** UNVERIFIED. I searched and found no Mixxx CDJ-3000 skin page. Only VirtualDJ forum threads about CDJ-3000 skins turned up (https://virtualdj.com/forums/253600/VirtualDJ_Skins/Controller_Skin_for_CDJ3000.html). The Mixxx skin forum was not reachable through search. What can be said from the format: such a skin would be built from the widget set above (waveform `Visual`, `Overview`, labels bound to track and time controls, PNG artwork, QSS). Whether it uses tricks beyond that is not known. Ask the user for the link.

**QML (newer).** Mixxx is moving from QWidget to QML for 3.0 ("New UI"), intended to "enhance customization" and "phase out our homemade theme system". Sources: https://mixxx.org/news/2025-08-06-qml-project/ and https://mixxx.org/news/2026-06-06-gsoc-2026-rebuild-latenight-qml. A first QML skin, LateNight QML, lives in `res/skins/LateNightQML`; it needs a build from `main`, the `--developer` flag, and selection under Preferences > Interface; it is a "first draft". How QML skins bind to controls is NOT stated in those pages (unverified). A third-party fork, reMIDj, ships a QML skin (search result only; unverified).

## 2. Controller mappings

**Format.** An XML file (root `MixxxControllerPreset`, with `mixxxVersion` and `schemaVersion` attributes; `<info>`, `<controller>`, `<controls>`, `<outputs>`, plus script file references) maps MIDI messages to controls, and a JavaScript file does the clever parts. Each `<control>` has `<group>`, `<key>`, `<status>`, `<midino>`, optional `<options>` (Invert, Rot64, SelectKnob, fourteen-bit...). Outputs drive LEDs. Multicolour LEDs, VU meters and SysEx need scripting. Source: https://github.com/mixxxdj/mixxx/wiki/MIDI-controller-mapping-file-format. HID mappings have a separate page (https://github.com/mixxxdj/mixxx/wiki/HID-&-USB-Bulk-controller-mappings; title only, not read). A MIDI Learning Wizard writes a first XML file.

**Script API.** Source: https://github.com/mixxxdj/mixxx/wiki/Midi-Scripting
- `engine.getValue / setValue` (control's own scale); `engine.getParameter / setParameter` (0 to 1).
- `engine.makeConnection(group, control, callback)` returns an object with `disconnect()`, `trigger()`, `isConnected` (2.3+). `engine.trigger()` fires callbacks.
- `midi.sendShortMsg`, `midi.sendSysexMsg` for output (LEDs).
- `engine.beginTimer(ms, fn, oneShot)`, `engine.stopTimer(id)`; 20 ms resolution.
- `script.*` helpers; `init(id, debugging)` and `shutdown()` entry points; `console.log` (2.4+, `print()` deprecated).
- Engine: QJSEngine (2.4+), ES7 without ES6 modules.
- Control `[App],gui_tick_50ms_period_s` is the manual's advice for slow animations such as VU meters.

**Components JS** (2.1+, uses Lodash). Source: https://github.com/mixxxdj/mixxx/wiki/Components-JS. Classes: Component (base), Button (push/toggle/powerWindow, LED on/off), Pot (soft takeover, 14-bit, relative), Encoder, ComponentContainer (layers, shift/unshift), Deck (switches group between decks 1 and 3), EffectUnit. Mappings subclass Deck and make components in `init`. Newer versions can register MIDI input handlers from JavaScript, so XML is not always needed.

**Sandbox and limits.** UNVERIFIED. No page I read describes file, network or time limits. Documented limits are only: 20 ms timer resolution, a reserved handler name (`incomingData`), pending timers are not run at shutdown (bug 1660488). Scripts call into the same control system as the GUI.

**Where user mappings live.** `controllers` folder in the Mixxx settings folder: Linux `~/.mixxx/controllers`, Windows `C:\Users\<name>\AppData\Local\Mixxx\controllers`. System mappings: `C:\Program Files\Mixxx\controllers`. Source: https://github.com/mixxxdj/mixxx/wiki/Controller-mapping-file-locations. Reload behaviour is not in what I read: UNVERIFIED.

## 3. Effects

- Four effect units, each with up to three effects in series; units can be chained; units can take decks, mics, aux, main mix, headphone mix. Chain presets 1 to 4 are selectable from controllers (2.4). Source: https://manual.mixxx.org/latest/en/chapters/effects.html
- Two backends: built-in ("native") and LV2. Effect manifests declare name, parameters, ranges, defaults. Users can blacklist LV2 effects, show/hide/reorder parameters, and save chain presets as XML. Source: https://github.com/mixxxdj/mixxx/wiki/Effects-Customization (a 2018 GSoC page; some items were "in progress" then).
- LV2: 2.2 release notes say enabled on Linux and macOS, not Windows (quoted in a search result from DJ TechTools, https://djtechtools.com/2018/09/19/mixxx-2-2-beta-gui-scaling-lv2-fx-plugins-faster-development-cycles/). Current Windows status: UNVERIFIED.
- VST effects: only a feature request found (https://bugs.launchpad.net/bugs/1740335). Plugin process separation is a blueprint, not shipped as far as I could see (https://blueprints.launchpad.net/mixxx/+spec/plugin-process-separation).
- So: user-extensible = LV2 plugins (where supported), chain presets, parameter layout, blacklist. New built-in effects need a rebuild.

## 4. Decks

Deck, sampler, preview deck, mic and aux are fixed types in code. Users and skins only change counts (`num_decks`, `num_samplers`) via skin attributes or scripts. I found no hard cap statement. No way to add a different deck type (synth, drum machine) without changing C++ was seen. Sources: Creating-Skins; mixxx_controls manual. Note the "no new deck type" part is an inference from absence.

## 5. Installing add-ons

- Skins and mappings: copy a folder or files into the user folder, restart (skins) or reload (mappings, unverified). No in-app installer, no package format, no signature.
- Versioning: skin manifest has a `version` field and `mixxxVersion/schemaVersion` exist on mappings, but a 2011 design page only *proposed* a required-Mixxx-version range in the skin manifest (https://github.com/mixxxdj/mixxx/wiki/skinning_engine). I saw no evidence that Mixxx refuses a skin on version.
- Sharing: skins in the Mixxx forum skin section and on KDE Store/Pling (e.g. https://store.kde.org/p/1219699, Deere 2010). Mappings are shared on the wiki, forum and as GitHub pull requests into the shipped set (the manual/search results mention many; the "200-plus mappings" figure in BACKLOG V2-087 is not re-verified here). The forum site (mixxx.discourse.group) was not returned by search: UNVERIFIED.

## 6. Pain points

- Control renames break mappings and skins. The "Updating controller mappings" page lists many: 2.0 renamed sync, LED, filter and effects controls; 2.1 changed loop and beatjump controls; 2.4 replaced `[Master]` with `[App]`. Source: https://github.com/mixxxdj/mixxx/wiki/Updating-Controller-Mappings. That page lists no schemaVersion enforcement.
- Skins: skin menus depend on selectors a custom skin may lack; during 2.4 not all skins supported the quick-effect selector (https://bugs.launchpad.net/mixxx/+bug/1948537); effects on decks 3 and 4 failed after switching from a skin (https://bugs.launchpad.net/mixxx/+bug/1946811).
- Scripts: a script setting NaN froze the GUI about 20 s (https://bugs.launchpad.net/bugs/1520060); timers in a thread with no event loop never fired; loop halve/double hang from a script (https://bugs.launchpad.net/mixxx/+bug/1576819). Playback was often unaffected while the GUI froze. Many reports are old and marked fixed.
- I did not find forum threads (discourse) on these; bug tracker only.

---

## 7. Ideas for Harvesta

Fit key: HV-111 = skins as folders with skin.json, closed bind list (BACKLOG.md); V2-087 = Luau scripting; V2-070/071 = SDK and run-time modules; V2-073 = VST3 slots. Note: `reference/requirements/specs/skin-format.md` does not exist at that path in the repo today (the HV-111 row cites it); check before writing against it.

1. **Skin = folder in a user folder next to built-ins; copy-to-edit.** Source: Creating-Skins. Fit: already HV-111 (%APPDATA%\Harvesta\skins). Add: tell users to copy a built-in, never edit it, since updates overwrite.
2. **Skin sets how many decks/samplers via manifest attributes.** Source: Creating-Skins (`num_decks`). Fit: gap. HV-111 has no deck-count field. Needs a rule that it is capped by what the engine supports.
3. **Bind by stable group+key names, with a documented control list carrying "new in / deprecated / removed" notes.** Source: mixxx_controls manual. Fit: HV-111 has a closed bind list; add per-id version notes and an alias table so a renamed id keeps old skins working. This is the main thing Mixxx lacks (see pain points).
4. **Bind transforms (invert, not, equals) and property binds (visible, highlight).** Source: Creating-Skins. Fit: HV-111's closed list covers values, not transforms; small, data-only addition that lets skins show/hide parts (e.g. a CDJ-style info panel) without code.
5. **Declared minimum app version in the skin manifest, enforced.** Source: Mixxx only proposed it (skinning_engine page). Fit: HV-111 already refuses a newer format version; add "needs bind list version N" so a skin using an id from a later release is refused with a message.
6. **Skin previews and per-scheme (dark/light) images.** Source: Creating-Skins (2.1, 2.3 notes). Fit: not in HV-111; cheap, helps a skin picker.
7. **Chain presets as plain XML/JSON files plus parameter show/hide/reorder.** Source: Effects-Customization. Fit: new for 1.3/1.4 effects; fits V2-070 (control lists) if the preset format is the same one modules use.
8. **LV2/CLAP style plug-in effects with blacklist.** Source: Effects-Customization (blacklist), manual. Fit: V2-070 CLAP-compatible contract and V2-073 VST3 adapter. Add a per-plug-in blacklist and, from the Mixxx blueprint, run foreign plug-ins out of process (V2-073 already says hidden worker).
9. **Mapping = declarative file + script helper library, not raw script.** Source: Components JS. Fit: V2-087 already lists a Components-style library and layers. Keep the declarative part (XML-like) so simple mappings need no script at all.
10. **Script safety by design.** Source: Mixxx bug reports (NaN freeze, timer thread, shutdown timers). Fit: V2-087 already says time budget, errors stop only the script, never on audio thread. Add: validate numbers (reject NaN/inf) at the command boundary; run script shutdown timers cleanly; offer a coarse 50 ms tick for meters (Mixxx's `gui_tick_50ms`).
11. **Separate "script reads a control by name, with scale doc" API (getValue vs getParameter 0 to 1).** Source: Midi-Scripting. Fit: V2-087; decide one normalised scale to avoid confusion.
12. **Console log and a MIDI-learn wizard that writes the first file.** Source: mapping format page. Fit: V2-087 console already listed; learn-wizard output is a good test for the file format.
13. **In-app "install from zip/folder" with version check, signature optional.** Source: gap in Mixxx (manual copy only). Fit: V2-071 covers modules, not skins; propose that skins and mappings go through the same package label (version, needs, provides) so one installer serves all. Not in HV-111 today.
14. **Plan the move away from a fixed widget set early.** Source: Mixxx's own switch from XML to QML (news 2025-08-06). Fit: HV-111 is a closed bind list on picture layers. Mixxx's reason for moving was customisation limits and maintenance of "homemade theme system". Keep skin.json small and document that richer skins (custom widgets, logic) come only through V2-070 components, so the format is not stretched.
15. **New deck types are code, not skins.** Source: absence in Mixxx (section 4). Fit: this is what V2-070/V2-071 and V2-073 provide for Harvesta; Mixxx offers no precedent to copy. Say so in the requirements.

### Fit table

| Plan | Covered by Mixxx facts | Gap vs Mixxx |
|---|---|---|
| HV-111 skins | Folder, user dir, manifest, bind by name | Add transforms, deck-count field, alias table for renamed ids, min-version check, previews |
| V2-087 Luau | Declarative file + helper lib + engine callbacks + timers | Mixxx has no sandbox statement; ours must (time budget, no file/network, NaN guard) |
| V2-070/071 SDK, modules | Mixxx has no module system; only skins, mappings, LV2 | Package label and installer shared with skins/mappings |
| V2-073 VST3 | Mixxx has only requests and a process-separation blueprint | Out-of-process plug-ins is the lesson |

### Things I could not verify
- The CDJ-3000-style Mixxx skin (no page found).
- Any sandbox or resource limits on Mixxx scripts.
- How and when mappings reload; whether skins reload without restart.
- How QML skins bind to controls and where user QML skins will live.
- Current LV2 status on Windows.
- Whether Mixxx checks skin or mapping versions at load (no evidence found either way).
- Anything from mixxx.discourse.group (forum not returned by search); source-file paths in the repo (no code read).
