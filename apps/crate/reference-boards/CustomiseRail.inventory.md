# Customise the rail — inventory

Checklist DEV3 builds against. The board CustomiseRail.dc.html is the standard; every line below is on it. Static board: it draws the Home page (imported from Main, see Main.inventory.md) with two layers on top.

## Layer 1: rail context menu (right-click the rail)
1. Menu "Rail menu", 220 px wide, at the top-left over the rail, two items:
   1. "Customise the rail…" (shown hovered)
   2. "Reset the rail" (muted text)

## Layer 2: dialog "Customise the rail" (460 px)
2. Header: "Customise the rail"; right sub "drag ⋮⋮ to reorder · switch off to hide".
3. Section label "In the rail". Rows (40 px: drag handle, icon, name, note, switch):
   1. ⌂ "Home" — "opening page · always first" — "fixed" (no handle, no switch)
   2. ⋮⋮ ♪ "Library" — switch on
   3. ⋮⋮ ⇩ "Import" — switch on
   4. ⋮⋮ ⌕ "Get music" — switch on
   5. ⋮⋮ ⚡ "Organise" — switch on
   6. ⋮⋮ ▶ "Gigs" — switch on
   7. ⋮⋮ ⇪ "Export" — switch on
   8. ⚙ "Preferences" — "always last" — "fixed" (no handle, no switch)
4. Section label (above a line) "Not in the rail (switch on to add)". Rows, muted text, switch off:
   1. ◉ "Recordings" — "shelf"
   2. ♫ "Sounds" — "shelf"
   3. ☆ "Want list" — "from Get music"
   4. ▣ "Devices" — "other libraries"
5. Footer: blue text "Reset to default"; primary button "Done" (right).

## Behaviour described by the board
6. Drag ⋮⋮ reorders the six movable items; switching off moves an item to the "Not in the rail" list; switching on adds it back. Home is always first, Preferences always last, both fixed.
