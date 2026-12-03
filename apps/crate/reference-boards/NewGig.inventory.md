# NewGig: inventory

Checklist DEV3 builds against. The board (NewGig.dc.html, canvas title "CURATED: New gig from a template or a past gig") is the standard; the board is static.

## Background and scrim
1. Behind the dialog: the Gigs page (see Gigs.inventory.md), full size.
2. Scrim over it: near-black, 62 % opacity.

## Dialog (aria-label "New gig from a template", 1160 px wide, at x380 y150, radius 12, shadow)
1. Title "New gig"; sub "Start from a template or from a past gig".
2. Footer note "Nothing is changed in the template or in the past gig."; buttons "Cancel", primary "Create gig".

## Left column, label "BASIS" (460 px, radio-style choices, one selected)
Each choice: round check, name, grey right text, slot chips (grey) indented below.
1. Selected (blue border, selected fill, filled check ✓): "Wedding" · "15 h · used 6 times"; chips Warm-up, Afternoon, Evening, Peak time.
2. "Club night" · "6 h · used 7 times"; chips Opening, Main, Closing.
3. "Birthday" · "6 h · used 3 times"; chips Arrival, Party, Late.
4. "Martin and Jenna's wedding" · "a past gig, as a basis"; chips Warm-up, Afternoon, Evening, Peak time.
5. "Blank" · "start from nothing"; chip "One slot".

## Right column, label "DETAILS"
1. Field "Gig name": "Sample party".
2. Field "Date": "20 Dec".
3. Field "Venue": "Sample venue".
4. Sub "Slots from the template. Rename, add, remove or reorder them in the gig."
5. Slot colour strip (12 px; blue, green, orange, red; flex 3/4/4/4).
6. Chips with coloured dot: "Warm-up · 12:00 – 15:00"; "Afternoon · 15:00 – 19:00"; "Evening · 19:00 – 23:00"; "Peak time · 23:00 – 03:00".
7. Ticked checkbox "Copy the track lists too (not just the slots)".

## Behaviour
1. Static board. Choosing another Basis would change the chips and slot list (not drawn).
