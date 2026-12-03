# GigTimes: inventory

Checklist DEV3 builds against. The board (GigTimes.dc.html, canvas title "CURATED (approved 1 Dec): a gig, "Change times…" for a slot") is the standard; the board is static.

## Background and scrim
1. Behind: the GigView page (see GigView.inventory.md), full size.
2. Scrim: near-black, 62 % opacity.

## Dialog (aria-label "Change times", 520 px wide, at x700 y270)
1. Header: "Change times"; sub "Evening"; close "×" (aria-label "Close").
2. Slot strip (12 px): Warm-up blue (dimmed 50 %), Afternoon green (dimmed), Evening orange (wider, flex 4.5, white outline = the slot being changed), Peak time red (dimmed).
3. Field "Starts": "19:00" (140 px).
4. Field "Ends": "23:30" (140 px).
5. Grey text "4 h 30 min".
6. Ticked checkbox "Move the later slots too".
7. Sub under it "Peak time: 23:30 – 03:30".
8. Footer: "Cancel", primary "Save times".

## Behaviour
1. Static board. The Evening length shown (4 h 30 min) is the edited value; the later slot preview moves by the same 30 minutes when the box is ticked.
