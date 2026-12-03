# GigMove: inventory

Checklist DEV3 builds against. The board (GigMove.dc.html, canvas title "CURATED (approved 2 Dec): the list picker for "Move to another list…" (other track lists in this gig, names only)") is the standard; the board is static. It is the GigTick board (see GigTick.inventory.md and GigView.inventory.md for everything unchanged) with the picker opened.

## What differs from GigTick
1. In the right-click menu "Ticked tracks" (heading "2 tracks"): the highlighted row is now "Move to another list…" (it was "Remove from list"). Items in order: Remove from list; Move to another list… (highlighted); Export….
2. A second menu opens beside it: the list picker (aria-label "Lists in this gig", 210 px wide, at left 386 px, top 166 px, over the Peak time column). Names only, no counts, no search, no separators, in this order:
   1. Late melodic.
   2. Closer.
   3. Doors and arrivals.
3. Peak hour open with the same four rows: Sample track 10 (unticked), Sample track 11 (ticked), Sample track 12 (ticked), Sample track 13 (unticked); each "23:00", key 8A, BPM 124.

## Other states drawn
Same as GigTick: Warm-up rename state, Evening slot menu open (Rename; Change times…; Move left; Move right; Duplicate slot; Remove slot in red), Gig check panel (4 to fix), "+ Add slot".

## Behaviour
1. Choosing a name in the picker moves the ticked tracks into that list of this gig.
