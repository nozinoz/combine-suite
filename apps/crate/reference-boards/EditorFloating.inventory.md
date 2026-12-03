# EditorFloating: inventory

Checklist DEV3 builds against. The board EditorFloating.dc.html is the standard; it composes two other boards (Library and Editor), so build from those inventories too. Static board.

## Layers (bottom to top)
1. Full-size Library page (the Library board, 1920x1080) underneath.
2. Scrim: 62 % near-black over the whole page.
3. Floating window: left 240, top 150, 1440 px wide, max height 880, 1px #3A3F48 border, radius 12, background #111317, clipped; it contains the Editor board (see Editor.inventory.md).
4. Caption chip above the window (left 240, top 112): "Opened from Edit grid and cues · floats over the library · Esc or Done closes it" (12 px, text2, bar colour 92 % opacity, line2 border, radius 6).

## Behaviour (from the caption)
1. Opened from the Library "Edit grid and cues" action.
2. Floats over the library with the Library still visible but dimmed.
3. Esc or the Editor's Done button closes it.
