# HV-284: how Traktor and Mixxx give a controller its first mapping (facts), 30 Nov 2026

Read-only study (REA before borrowed specs). Facts only, my own words, **no code or file content copied**; nothing was run or installed. DEV1 for Packaging/Strategy. Sources: the Traktor Pro 4 manual text already in this repo (`reference/manuals/Traktor-Pro-4-Manual-English.txt`, Controller Manager chapter, lines ~5425-5640 and 7605+), and the read-only Mixxx source clone (`vendor-src/mixxx`, 2.7-alpha: `src/controllers/`, `res/controllers/`). Traktor's own program files were NOT opened; the Traktor side is what its manual says. Mixxx numbers below were counted by a script over the `*.midi.xml` files (data only).

## 1. Traktor Pro 4 (per its manual)

- **The first mapping is a shipped template, picked by the user.** Device Setup has `Add...`; its menu lists "all mappings for the devices natively supported by this version of Traktor" (a ready-made .tsi per device), plus `Generic Keyboard`, `Generic MIDI` (an empty mapping) and `Import` (a .tsi from disk). Nothing is applied automatically when a controller is plugged in for these, and a loaded mapping is never overwritten: every add creates a NEW device entry; the user deletes the ones not wanted.
- **All mappings are active at once.** In/Out ports default to "All"; the manual's first advice is to set the right port per mapping (or "None" to disable one). Duplicate, Export, Edit Comment and Show Version (of the underlying TSI) are the edit tools.
- **Everything after the template is by hand.** Assignment Table (Control, In/Out, Assignment Deck A-D / Device Target / Global, Mode, Mapped to, two modifier conditions, Comment), a `Learn` button that stays armed until pressed again (several assignments in one go), a drop-down to type a channel/number manually (the only way for outputs/LEDs), and per-control "Type of controller" (button / fader-knob / encoder) with interaction mode (Toggle, Hold, Invert, Direct) chosen by the user, never guessed. Up to 8 modifiers per mapping (M1-M8).
- **Device Target** (Deck A-D or Deck Focus) lets one template drive whichever deck is targeted.
- Not in the manual: any automatic recognition of an unknown MIDI controller; any suggestion of a mapping type from what the user touched.

## 2. Mixxx (source)

- **A mapping = XML + (almost always) a JavaScript file.** `<info>` (name, author, forum, manual), `<controller id>`, script files, then `<control>` rows (group, key, status, midino, options) and `<output>` rows (LED values).
- **Shipped library:** 144 `*.midi.xml` mappings in `res/controllers` (plus HID ones). **132 of the 144 name a script file of their own** beyond Mixxx's shared helper libraries; 12 are XML-only. Counted over all MIDI mapping files: 17,317 `<control>` rows, of which **8,569 (49%) are marked `script-binding`**, i.e. the real behaviour for those rows lives in the script, not in the XML. 69 of the 144 files have fewer than 20% such rows.
- **Coverage of Harvesta's curated list (HV-282, 21 models):** a mapping file of the same model exists in Mixxx for Numark Mixtrack Pro FX (225 rows, 223 outputs), Pioneer DDJ-400 (199) and DDJ-FLX4 (281), Roland DJ-505 (364), Novation Launchpad family (several); **none found by name** for DDJ-FLX6, Reloop Mixon 4, Traktor Kontrol S2, Akai AMX, Rane Performer. (Reloop/Hercules/Denon/Numark/Behringer have several other models.)
- **Choosing the mapping:** in the controller's preferences page the user picks from a drop-down (user mappings first, then system mappings). A mapping can be pre-selected by product match, but **for MIDI controllers the match function is a stub that always says "no match"** (source comment: product-info matching is not implemented for MIDI devices yet); only HID and bulk-USB devices match on vendor/product id. So a MIDI controller is not recognised automatically; the user chooses, and the choice is stored per device.
- **Editing:** system mappings are read-only; copies and edits go to a user mappings folder that is searched first.
- **Learn wizard (MIDI only).** The user clicks a Mixxx control, then moves one control on the hardware; Mixxx collects the messages and **guesses the control's type from their statistics** (opcodes, channels, controls, value histogram, size of jumps between values). Cases it recognises, in words:
  1. button sending note-on 0x7F / note-off 0x00 (one control, one channel);
  2. button sending only note-on (0x7F down, 0x00 up);
  3. a "toggle switch": a single value, only min or max, note-on or CC (set as a switch);
  4. a two's-complement ticker (CC, no 0x00 value, values 0x01/0x7F repeating, or jumps of 0x60 or more): selector knobs, some jogs;
  5. a "spread 64" ticker (values both sides of 0x40, never 0x40);
  6. a plain 7-bit knob (one CC; a note-on from the same control is bound to "reset to default" where that exists);
  7. a 14-bit knob: two CC numbers with equal message counts above 10; the least significant one is found because its values jump far more between messages.
  It says "unable to detect, be sure to touch only one control at once" when none fits. Mixxx's own unit tests for these cases exist (`src/test`, learning utils).

## 3. What Harvesta has now (for the gap)

- Built-in mapping functions for 4 models (Mixtrack Pro FX, DDJ-400, FLX4, FLX6) in `rig::KNOWN`; HV-283 recognition (`controller_check`: Ready / Supported by the curated list / Not recognised) and the "set up by learning" note (opens the existing guided learn, which has no type guessing today: it asks the user per control).
- TSI import for MIDI mappings (a Traktor .tsi can already become a Harvesta mapping); mapping export; button modes Toggle/Hold/Direct/Inc/Dec/Reset; controller types Button / Fader-Knob / Encoder per row with encoder modes; Soft Takeover per row (HV-106); 14-bit faders as an MSB with the LSB on the CC 32 above (HV-107, standard pairing). The encoder mode 3Fh/41h is Mixxx's spread-64 and 7Fh/01h is its two's-complement ticker. Not found in `keyboard.rs`: a 14-bit pair on CC numbers other than n and n+32. (The older Mixxx sweep of 15 Nov listed 14-bit and soft takeover as missing; they were added after it.)
- The guided set-up (`ui_rig::Guided`, `rig::GUIDE`) learns a FIXED list of steps, one control per step, and builds a mapping from them; it does not look at what kind of control the user touched.
- Facts file for one model's wire numbers: `reference/mappings/numark-mixtrack-pro-fx-facts.md` (from the community Mixxx mapping; unverified on hardware).

## 4. What this means for HV-284 (facts, no choice made)

- **Two sources of a first mapping exist in the field, and both are needed for the user's words** ("from a controller library or learned live"): a shipped template per model (Traktor, Mixxx), and live learning (Traktor: by hand; Mixxx: with type guessing).
- **Library:** Traktor ships them as data files per model. Mixxx's XML alone carries about half the behaviour; the rest is script, so an XML-to-Harvesta translation can give only the plain rows (about 8,700 of 17,300 rows) and needs a table from Mixxx control names to Harvesta actions. Coverage of the curated 21 by file name is in section 2 (several have a counterpart, five named ones have none); three of the four models Harvesta already maps by hand overlap with it.
- **Learned live:** Mixxx's type guess is a small, testable function over a few captured messages (cases 1-7 above); Harvesta's guided learn could use the same classification so that each learned control comes out as the right kind (button, switch, ticker, knob, 14-bit) without asking. Harvesta already has soft takeover and the standard 14-bit pairing ; only 14-bit pairs on other CC numbers would be new.
- **User remaps afterwards:** both products allow it (Traktor: edit; Mixxx: copy to the user folder); HV-284's "source stated, user can change" matches both.
- **Not found in either product:** automatic recognition of a MIDI controller; Harvesta's HV-283 recognition (by port name and the curated list) is already ahead of Mixxx's stub for MIDI.
- Unverified: I did not run Traktor or Mixxx; Traktor details come from its manual only ; the name matching is by file name, not by checking the wire numbers.
