# Browser Panel: Checklist (`BRW`)

Source baseline: Maschine `3.4.1` (`BrowserPanel.txt`) and user reference screenshots. All rows start `TODO`.

| ID | Item | Reference Metric / Token | Status |
|---|---|---|---|
| BRW-001 | Browser column is fixed `324 px` wide on `#181818` (`surface00`) and collapsible from header Browser toggle | `width: 324` (`$browserMainWidth`), `background-color: $colorSurface00` (`BrowserPanel.txt`) | TODO |
| BRW-002 | Top tab header is `32 px` tall with `Library` and `Files` tabs (`14 px` regular font, `12 px` left margin, `8 px` spacing) | `height: 32`, `margin-left: 12`, `spacing: 8`, `font-size: 14` (`BrowserPanel.txt`) | TODO |
| BRW-003 | Category icon row displays Projects, Groups, Sounds, Instruments, FX, Loops, Samples, and User/Factory toggle on right | 7 category icons + right-aligned User toggle (Screenshot 1) | TODO |
| BRW-004 | Product selector header shows active scope (`All Groups`, etc.) with visibility/preview icon | Expandable product drawer header (Screenshot 1) | TODO |
| BRW-005 | `TYPES` filter tag block renders collapsible section with wrap-layout chips (`Kits`, `Loops`, `MIDI Ext.`, `Multi FX`) | Dark tag chips, active highlight state (Screenshot 1) | TODO |
| BRW-006 | Search row includes magnifying glass icon, `216 px`+ filter input, clear `x`, and Favorites star filter toggle | `$autocompleteTextEditWidth: 216`, dark `#181818` input (`BrowserPanel.txt`, `Colors.txt`) | TODO |
| BRW-007 | Result list shows alternating/subtle dark rows with single-line item titles, thin scrollbar, and bottom shadow overlay | `BRWS_SHADOW_ResultListBottom` gradient behavior, selected row `#282828` (Screenshot 1) | TODO |
| BRW-008 | `Files` tab mode displays breadcrumb bar (`Workspace > C: > Users > ...`) and directory tree list | Matches Screenshot 3 left panel | TODO |
| BRW-009 | Browser footer bar provides Prehear speaker toggle + volume slider, `+ Routing`, `+ Patterns`, Info (`i`), and `Edit` controls | Footer anchored at bottom of `324 px` column (Screenshot 1) | TODO |
