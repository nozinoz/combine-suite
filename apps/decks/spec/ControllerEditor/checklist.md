# Controller editor with a picture (HV-285) checklist (CED)

Built as on the board: opens from the edit pencil or from "Set up by learning…"; picture with clickable hotspots; layers; side panel; four panel states; no-picture list. Image boxes are placeholders until real images exist. The user may supply his own photos or artwork (scaled only) and makers' official product images.

Board: board.dc.html. Status values: TODO, BUILT, DIMMED, HELD. Every row starts TODO.

| ID | Item | Where decided | Status |
|---|---|---|---|
| CED-001 | Opening A: the edit pencil on a controller row opens the editor for that controller | 30 Nov HV-285: "ill go with your recommendation" | BUILT (ui_ceditor.rs; picture from the layout file) |
| CED-002 | Opening B: "Set up by learning…" from the HV-283 note opens the editor already in learn mode | 30 Nov HV-285: "ill go with your recommendation" | BUILT (ui_ceditor.rs; picture from the layout file) |
| CED-003 | Window title reads "Controller editor · <controller name>" (example "Controller editor · Numark Mixtrack Pro FX") with a close "×" | 30 Nov HV-285 | BUILT (ui_ceditor.rs; picture from the layout file) |
| CED-004 | Layer switch with three choices: "Normal", "Shift", "Deck 3/4" | 30 Nov HV-285 (Normal/Shift/Deck 3-4 layers) | BUILT (ui_ceditor.rs; picture from the layout file) |
| CED-005 | Hint under the layer switch: "Press a real control and its twin lights." | 30 Nov HV-285 | BUILT (ui_ceditor.rs; picture from the layout file) |
| CED-006 | A picture of the controller with clickable hotspots; dashed outline = a control, solid outline = the selected one; hotspot positions come from the controller's layout file | 30 Nov HV-285 | BUILT (ui_ceditor.rs; picture from the layout file) |
| CED-007 | Picture source P1: the maker's official image (placeholder text "maker image · Numark Mixtrack Pro FX (placeholder, from the maker)") | 30 Nov HV-285: "both" | BUILT (ui_ceditor.rs; picture from the layout file) |
| CED-008 | Picture source P2: the user's own image (placeholder text "his image · his own photo or artwork, scaled only (placeholder)"); same hotspots on either picture | 30 Nov HV-285: "both" (his images, scaled only, and makers' official product images) | BUILT (Maker image / My image buttons, placeholder text, Add my image picks a file that is only read and scaled; same hotspots on either) |
| CED-009 | Side panel heading names the selected control (example "Deck 1 · Play/Pause") | 30 Nov HV-285 | BUILT (ui_ceditor.rs) |
| CED-010 | Side panel S2 (a control selected) shows "Message" "Note On · channel 1 · note 11", "Function" "Deck 1 · play/pause", "With Shift" "Deck 1 · cue (play from start)", "Light" "follows play state" | 30 Nov HV-285 | BUILT (labels and fields in ui_ceditor.rs; the values come from the real mapping, so the sample numbers and control names of the board differ only where the real mapping does) |
| CED-011 | Side panel buttons: "Change function…", "Learn", "Clear" | 30 Nov HV-285 | BUILT (ui_ceditor.rs; learn-mode test in visual_tests) |
| CED-012 | Side panel S1 (nothing selected): "Click a control on the picture, or press it on the controller: its twin lights here." | 30 Nov HV-285 | BUILT (ui_ceditor.rs; learn-mode test in visual_tests) |
| CED-013 | Side panel S3 (learning): heading, then "Waiting… press the control on the controller. Press Esc to stop." and a "Cancel" button | 30 Nov HV-285 | BUILT (ui_ceditor.rs; learn-mode test in visual_tests) |
| CED-014 | Side panel S4 (mapped): heading, a "✓ mapped" mark, then the same fields as S2 and the same three buttons | 30 Nov HV-285 | BUILT (a drawn check mark and "mapped") |
| CED-015 | Editor footer buttons: "Show as list", "Test all controls", "Close" | 30 Nov HV-285 | BUILT ("Test all controls" is a toggle: each control pressed on the controller is ticked off on the picture; needs hardware to see) |
| CED-016 | Pressing a real control on the hardware selects its hotspot and lights its twin on the picture | 30 Nov HV-285 | BUILT (a message from the hardware selects the control and lights its twin; test a_control_pressed_on_the_controller_lights_its_twin; hardware to see it live) |
| CED-017 | No-picture variant: text "No picture for this controller. Here are its controls as a list; you can add your own image later." | 30 Nov HV-285 | BUILT (ui_ceditor.rs list_view) |
| CED-018 | No-picture list columns in order: "Control", "Message", "Function"; example rows "Deck 1 · Play/Pause" "Note On · ch 1 · 11" "Deck 1 play/pause"; "Deck 1 · Cue" "Note On · ch 1 · 12" "Deck 1 cue"; "Deck 1 · Jog (touch)" "Note On · ch 1 · 54" "Deck 1 jog touch"; "Crossfader" "CC · ch 1 · 8" "Crossfader"; "Browse knob" "CC · ch 1 · 1" "Browse"; "Pad 1" "Note On · ch 5 · 20" "Hot cue 1" | 30 Nov HV-285 | BUILT (list_view; message and function texts come from the real mapping) |
| CED-019 | No-picture buttons: "Learn", "Build my layout…" (the unknown-controller path) and "Add my image…" | 30 Nov HV-285: "no-picture control list with Build my layout / Add my image" | BUILT (Learn, Build my layout opens the guided setup, Add my image picks the user's own image) |
| CED-020 | Until real images exist the picture area shows a grey placeholder | 30 Nov HV-285: "grey picture placeholders until real images" | BUILT (grey striped placeholder) |
