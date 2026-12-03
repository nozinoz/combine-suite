# HV-193: clean install and first controller, desk audit (Traktor Kontrol S4 as the example)

Author: DEV1. Date: 2026-11-23. Checked in code at **origin/v1.1-integration 50a71b45** (read only). DESK PART ONLY: no install, no run, no hardware, nothing sent to any device. File:line are in `app/src/`.

## What the path is today (S4 plugged in, clean machine)

1. **Setup exe** (setup.rs wizard: Welcome, System check, Options, Installing, Done). The System check (`syscheck.rs`) lists the ASIO drivers it finds (`syscheck.rs:177-183`) and the controllers as information only (`syscheck.rs:188-204`). It installs no driver and no pack. The Runtime check says nothing extra is needed (`syscheck.rs:206-208`).
2. **First run guide** (`firstrun.rs:10-35`, 12 steps). The Hardware step recognises devices with `rig::scan` (`rig.rs:227-235`) against a fixed list `KNOWN` of six devices: Xone:DB2, Kontrol X1 MK1, Mixtrack Pro FX, DDJ-400, DDJ-FLX4, DDJ-FLX6 (`rig.rs:54-109`). Nothing else is "known".
3. **Controllers step** (`ui_rig.rs:~850-890`): a known controller gets "Use the ready-made mapping"; any MIDI port that is not known is listed by its port name with "Guided set-up". Then "Test your controls" (`ui_firstrun.rs:542-598`).
4. **Preferences > Controller Manager** (`ui_controller.rs:~1000-1030`): Add... > Generic MIDI, Import, Import from Traktor (.tsi), Guided Set-up, Built-in controller.

## Where an S4 owner gets stuck (ranked by how likely a new user hits it)

| # | Stuck point | Where | What happens |
|---|---|---|---|
| 1 | **The S4 is not a known device.** No USB id, no MIDI name, no mapping, no driver text for it. | `rig.rs:54-109` (KNOWN has 6 entries) | The Hardware step shows nothing for it. If its MIDI port shows up it appears only as a bare port name under "Controllers" (`ui_rig.rs:~873`). The maker's driver is never named or checked. |
| 2 | **No ready-made mapping, and the only path is the 10-minute Guided set-up.** | `ui_rig.rs:~875`, `rig.rs:614-650` (GUIDE) | The guide asks for 2 decks only (Play, Cue, Sync, Volume, Tempo, 3 EQs, Filter, monitor cue, Load per side; crossfader, browse, master, cue mix; Shift and 6 shifted keys). It has **no jog, no pads, no loop or beat-jump knob, no FX, no deck C/D, no LEDs**. Everything an S4 is for beyond the basics must then be learned by hand in the Assignment Table. |
| 3 | **If the S4 is not a MIDI device to Windows, Harvesta has nothing to map.** `unknown_midi` and the guide work from MIDI port names (`rig.rs:201-210`); the only other native route is the X1's own USB protocol (`ui_controller.rs` X1_VID/PID, `syscheck.rs:191`). | `rig.rs:201`, `syscheck.rs:188` | A controller that talks a maker-specific USB (HID) protocol is simply not listed: the Controllers step says "No controller found. Plug one in and press Scan again" (`ui_rig.rs:~870`) while the S4 is plugged in. **Not checked: which protocol each S4 generation uses; needs NI's published pages or the device.** |
| 4 | **No driver guidance when the maker's driver is missing**, for any controller not in KNOWN. `driver_notice` (`rig.rs:213-225`) only fires for known devices whose driver is `Missing`. | `rig.rs:213` | A new user with an S4 and no NI driver gets silence, not "install this". |
| 5 | **HV-165 (Fix it for me) cannot see a controller without a ready-made mapping.** `mapping_items` skips any device that has no `midi_name` and `mapping` (`pregigfix.rs:133-148`). | `pregigfix.rs:136` | The pre-gig check says nothing about an S4 with no mapping. A user who skipped the Controllers step is never reminded. |
| 6 | **Sound path with an S4 that is also a sound card.** With no ASIO driver the check only says Harvesta plays through Windows sound, "lower latency" with the interface's own ASIO (`syscheck.rs:177-183`, Info level, not a warning). The Sound step is how the user picks the card (`ui_firstrun.rs:~640`). | `syscheck.rs:178` | It never links the S4's card to its ASIO driver or to the cue/headphone routing; a user with a 4-channel S4 card must find External or Internal mixing and cue pair themselves (the plan for 4 outputs is in `rig.rs:273-297`). **Not checked: which S4 models are sound cards.** |
| 7 | **Controller commands are held on the test page.** While the Controllers page is open all effects are dropped (`ui_controller.rs:1668-1670`). | `ui_controller.rs:1668` | Correct for safety, but there is no line on the page saying "nothing plays here; leave the page to try the decks", so a new user can think the mapping is broken (the page text only says "Nothing is played" for the lights, `ui_firstrun.rs:~559`). |
| 8 | **Test page only lights rows of Generic MIDI mappings with an In row.** No mapping, no controls to test. | `ui_firstrun.rs:547-556` | Says "No controller mapping to test yet. Set one up above" (`:~553`). Fine, but a user who gave up at #2 ends here. |
| 9 | **Lights and start-up SysEx go to the mapping's own named output port only** (good), but a guided mapping may have no Out port, so a controller with LEDs shows dark. | `ui_controller.rs:1679-1700` | The guide offers "No" on the light test with the text "its mapping needs an output port" (`ui_firstrun.rs:~525`), but offers no way to add one there. |
| 10 | **Harvesta text still says "Harvesta PRO"** in the System check and Setup text (`syscheck.rs` 16 places, `install.rs` 22, `rig.rs` 2), after the HV-187 rename. | `syscheck.rs:1,16,68,85`; `install.rs` | Cosmetic on its face, but the first screens a new user sees carry the old name. (Counts by `grep -c "Harvesta PRO"` at 50a71b45.) |
| 11 | **Packs (stems model, mapping packs):** Setup installs none (`syscheck.rs:206`: "Stems, where they are made, bring their own files"). The stems model is fetched later; the first-run guide's HeavyJobs step is the only place it is mentioned. | `syscheck.rs:206`, `firstrun.rs:36` | A new user who turns on stems before the model is there is not walked to it from the controller steps. Out of scope for the S4 itself, listed for completeness. |

## What the S4 path does well (so fixes do not break it)

- Nothing is installed or sent by Harvesta on its own: a driver installer runs only on the user's click (`rig.rs:237-248`), and output messages go only to a mapping's own port (`ui_controller.rs:1679`).
- Guided set-up refuses a control already learned for another step (`ui_rig.rs:113`), and held controller commands protect the music during the test.
- Preferences keeps everything editable afterwards (Controller Manager add, edit, import, export) as the user asked; a mapping set up in the guide is the same object the Controller Manager edits.

## What could NOT be checked without the real device

- How each S4 generation appears to Windows (MIDI, HID, sound card, which driver, which port names). This decides whether stuck point 1 and 3 are "no mapping" or "not seen at all".
- Which controls and LEDs an S4 sends and expects (needed for a real mapping and for the LED test).
- Whether the maker's driver and its control software must be installed first, and what they do to the MIDI port.
- Real jog, pad, FX and deck-C/D behaviour.

A sandbox or Yoga clean run (item 2 of the row) is not done here; it comes later under the HV-175 rules.

## Suggested rows (facts only; the owner decides)

1. A KNOWN entry for the S4 (name, maker, USB id, driver name and where to get it), once the device facts are published or read from a unit. Without it #1, #3 and #4 stay.
2. A longer guided set-up: jog, pads, loop and beat-jump, FX, deck C/D; or a ready-made S4 mapping like the DDJ ones (`controllers.rs:261-418`), marked "not tried on hardware" as those are.
3. Teach HV-165 about controllers with no ready-made mapping (an "unmapped MIDI port" item, `pregigfix.rs:133`).
4. One line on the test page that nothing plays while it is open (`ui_controller.rs:1668`).
5. Finish the HV-187 rename in the System check and Setup text.
