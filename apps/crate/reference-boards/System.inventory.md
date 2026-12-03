# System: inventory

Checklist DEV3 builds against. The board System.dc.html is the standard (design system: tokens, type, space and controls); wording is verbatim. Static board.

## Shell shown on this board
1. Top bar 40 px: mark placeholder, "Crate"; right: red pill "Harvesta live · heavy jobs paused", small buttons "This laptop · C:\CrateLibrary" and "Open Harvesta".
2. Rail 80 px: Home (selected, first, no handle), then Library, Import, Get music, Organise, Gigs, Export each with a drag handle "⋮⋮" at top-left of its tile (customisable), then Prefs (no handle, last); bottom "Edit · View".
3. Footer 36 px: green dot "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right "Pre-listen · nothing playing · Headphones (cue)".
4. Main: three cards in a 3-column grid, 24 gap, 28 padding.

## Card 1: "Colour" (swatch 36x24, name 90 px, hex 80 px, role)
1. bg #0E0F12 "App ground"
2. bar #15171B "Bars, table head"
3. panel #121418 "Panels, sidebars"
4. raise #1E2127 "Buttons, inputs"
5. line #262930 "Dividers"
6. line2 #30343C "Control borders"
7. text #E8E9EB "Text"
8. text2 #B9BDC4 "Secondary text"
9. muted #8A8F98 "Labels, hints"
10. accent #4C9AFF "Accent"
11. accentfill #1D3A66 "Accent fill"
12. sel #1D2A3D "Selected row"
13. ok #5CC98A "Good"
14. warn #E3C06A "Attention"
15. danger #F28B82 "Problem"

## Card 2: "Type, space, shape"
1. "Page title 20 / 500" (t1)
2. "Section title 15 / 500" (t2)
3. "Body 13 / 400, Inter"
4. "Secondary 12 · muted on dark, 5.5:1 or better"
5. "Label 11, capitals" (uppercase label style)
6. "Crate wordmark, thin Helvetica" (Helvetica Neue Light 16)
7. Table: "Spacing" "4 · 8 · 12 · 16 · 24"; "Radius" "6 small · 8 controls · 10 cards · 12 windows"; "Control height" "26 small · 32 standard · 36 search"; "Shell" "top bar 40 · rail 80 · panel 340 · footer 36"; "Page header" "64, title 20, actions right".

## Card 3: "Controls"
1. Buttons: "Secondary", primary "Primary", small "Small", icon button "≡" (aria-label "Icon").
2. Chip "key:8A ×"; pills: green "checked", amber "attention", red "problem".
3. Two toggles (on, off); checkbox checked "✓" + "Checked"; checkbox empty + "Unchecked".
4. Notice, amber (ⓘ): "Notice, attention (amber)".
5. Notice, green (🔒): "Notice, reassurance (green), e.g. read only".
6. Choice row (round ✓, selected fill, blue border): "Choice row (one of several)".
7. Segmented switch: "List" (on), "Columns", "Covers", "Grouped".
8. Input with text: "Input with text".
9. Progress bar at 60 %.
10. Note (sub): "Right panels: › in the header collapses to a 40 px strip with ‹ and a vertical label. Ctrl+B toggles. Home first and Preferences last in the rail, neither hideable; right-click the rail to customise. No channel letters, no version tags in any label."

## Behaviour
1. Static: no script.
