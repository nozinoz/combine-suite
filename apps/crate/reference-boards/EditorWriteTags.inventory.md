# EditorWriteTags: inventory

Checklist DEV3 builds against. The board EditorWriteTags.dc.html is the standard; wording is verbatim.

## Layout
1. Background: the EditorFloating board (Library with the floating Editor) full size, dimmed by a 62 % near-black scrim.
2. Centred modal dialog (role dialog, aria-label "Write tags to file"), 720 px wide, bg #1A1D22, 1px #3A3F48 border, radius 12, large shadow. Placed left 600, top 340 on the 1920x1080 board.

## Header
1. Title "Write tags to file" (t2).
2. Sub line: "Nightcall.flac" (the file name).

## Body
1. Label (uppercase small): "What will change in the file".
2. Table of changed tags only, each row 34 px, 4 columns: tag name (70 px, sub colour) | old value (text2 colour) | "→" (28 px, muted, centred) | new value (normal text colour). Rows:
   - Title | Nightcall (2) | → | Nightcall
   - Artist | (empty) | → | Kavinsky
   - Year | 2009 | → | 2010
3. An empty old value is shown as "(empty)".

## Footer
1. Left note (sub): "Crate keeps these edits in its own library unless you write them."
2. Buttons on the right: "Cancel" (normal), "Write" (primary).

## Behaviour
1. Static board: no script state. The error variant is a separate PROPOSED board (EditorWriteTagsError) and is not part of this list.
