# GigRules: inventory

Checklist DEV3 builds against. The board (GigRules.dc.html, canvas title "CURATED (approved 1 Dec): a gig, "+ From rules" (the smart playlist rule box, reused)") is the standard; the board is static.

## Background and scrim
1. Behind: the GigView page (see GigView.inventory.md), full size.
2. Scrim: near-black, 62 % opacity.

## Dialog (aria-label "Track list from rules", 640 px wide, at x640 y210)
1. Header: "From rules"; sub "Evening · 19:00 – 23:00"; close "×" (aria-label "Close").
2. Step 1, label "NAME": empty field with placeholder "Name the track list".
3. Step 2, label "RULE": text box (mono font, blue border, 64 px min height) holding `bpm:122-126 rating:>=3 genre:"deep house"`; sub "The same text as the search box. Use AND, OR, -( … ) for groups; up to 4 levels."
4. Step 3, label "CHIPS AND CANONICAL TEXT": chips "bpm 122-126", "rating ≥ 3", "genre deep house"; line "CANONICAL" label + mono text `bpm:122-126 rating:>=3 genre:"deep house"`.
5. Step 4: sub "No problems with this rule."
6. Step 5 (right of step 4): green pill "64 tracks · 4:10 match".
7. Footer: "Cancel", primary "Add track list".

Steps are numbered 1 to 5 in small blue round badges.

## Behaviour
1. Static board; shown state is a valid rule (no problems, matches counted). Error and empty states are not drawn.
