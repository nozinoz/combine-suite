# GigTick: inventory

Checklist DEV3 builds against. The board (GigTick.dc.html, canvas title "CURATED (approved 2 Dec): gig tick boxes, and a right-click menu on the ticked tracks (three items)") is the standard; the board is static. It is the GigView page (see GigView.inventory.md for every element that is unchanged: shell, tabs, title row, summary strip, energy bars, slot columns 1 to 3, Add slot, Gig check panel) with the additions below.

## What this board adds (Peak time column, list "Peak hour", open ▾, 38 · 2:30)
1. Every track row in an open list has a tick box at its left (16 px square, 4 px radius).
2. Rows, in order (tick | time | name | key green | BPM):
   1. Unticked | 23:00 | Sample track 10 | 8A | 124.
   2. Ticked (blue box with ✓, row fill = selected blue) | 23:00 | Sample track 11 | 8A | 124.
   3. Ticked (same look) | 23:00 | Sample track 12 | 8A | 124.
   4. Unticked | 23:00 | Sample track 13 | 8A | 124.
3. Right-click menu on the ticked tracks (aria-label "Ticked tracks", 230 px wide, floating beside the list):
   1. Small heading "2 tracks" (count of ticked tracks).
   2. "Remove from list" (highlighted/hover row on this board).
   3. "Move to another list…".
   4. "Export…".
   No separators, no other items.

## Other states still drawn from GigView
1. Warm-up slot name in rename state (blue-bordered field with caret).
2. Evening slot menu open: Rename; Change times…; Move left; Move right; Duplicate slot; Remove slot (red).
3. "Late melodic" ▸ 34 · 2:10 and "Closer" ▸ 20 · 0:30 collapsed; "+ Track list", "+ From rules"; "+ Add slot".

## Behaviour
1. Ticking is per track; the menu counts the ticked tracks and applies to all of them.
2. "Move to another list…" opens the picker drawn on GigMove.
