# GigCopy: inventory

Checklist DEV3 builds against. The board GigCopy.dc.html is the standard; wording is verbatim.

## Page
1. Title: "Gig library copy: copying, done, some files not on disk" (t1).
2. Note under title: Approved 2 Dec. New copy is the three lines "Copying X of Y", "Copied N of M tracks to <folder>" and "N not on disk, not copied". The board draws no button that starts the copy and no cancel; those are not drawn here.
3. Four cards side by side, each 380 px wide, each with a heading + sub caption above the card.

## Card base (same in all four)
1. Panel card (panel bg, 1px line, radius 10, padding 16); inside a block with a top 1px line, 12 px padding-top, 10 px gap.
2. Heading "Gig library copy" (t2).
3. Sub: "All track lists, frozen for the gig laptop."
4. Two-column grid (110 px label column, rest value), 12 px text:
   - "Tracks" | "212 + 40 spares · 7.9 GB"
   - "Send to" | "Gig laptop over your network"
5. No button, no cancel in any state.

## Four states
1. "Now · on the approved board": caption "The card as drawn. The board has no copy action and no progress." Card base only, nothing below the grid.
2. "A · copying": caption "While the copy runs: one line with the count, and a bar." Below the grid: line "Copying 84 of 212"; progress bar 8 px high, fill 40 %, accent blue.
3. "B · done": caption "Every track was copied: one green line with the folder." Below the grid: row with green "✓" (ok text colour) and "Copied 212 of 212 tracks to D:\Gig laptop copy".
4. "C · some files not on disk": caption "Some tracks have no file on disk: an amber line, and what was left out in grey." Below the grid: row with amber "!" (warn text colour), line "Copied 208 of 212 tracks to D:\Gig laptop copy", second line in grey sub text "4 not on disk, not copied".

## Behaviour
1. Static board: no script state, no interactions.
