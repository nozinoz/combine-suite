# HV-194 Preferences gap list, 24 Nov 2026 (DEV5)

Code read: branch `v1.1-hv194-prefs` (off 6e7a5593). Traktor side: the HV-078 audit and DEV3's sweep (hv194-prefs-sweep-and-add-controller-mockup.md). Nothing checked on the Yoga (no frames), and the installed Traktor was not opened.
Status key: WORKS = present and working; GREY = visible, not clickable (now with a plain reason and release); MISSING = not shown.

## A. Fixed in this branch
| Item | Page | Before | Now |
|---|---|---|---|
| Stem Files Location (box, "...", Default Dir) | Analyze Options | GREY, stale reason | WORKS: folder picker (outside music folders), saved as `stems_dir=`; stems already made stay put |
| Every greyed reason | all pages | reasons without a release | each says "not scheduled for a release yet" or "not planned" (guard test) |

## B. GREY on purpose (reason + release shown on hover)
| Item | Page | Status | Release |
|---|---|---|---|
| Save created Loops and Samples automatically | File Management | GREY | not scheduled; needs the Loop Recorder (DEV3) to write files |
| Input Deck A-D, Input FX Send (Ext), Output FX Return | Input/Output Routing | GREY | not planned (no line-in or timecode decks); FX send/return not scheduled |
| Effects routing "Send" | Effects, FX panel | GREY | not scheduled |
| External Clock Source LINK/EXT, Enable MIDI Clock | External Sync | GREY | not scheduled |
| Rec. Latency slider | Mix Recorder | GREY | not scheduled |
| Stripe View Fit "Record" | Decks Layout | GREY | not scheduled |
| Platter / Scope x4 | Decks Layout | GREY | not planned |
| Remix Decks can be Tempo Master; Remix Decks page; Remix Sets Dir | Decks Layout, Remix Decks, File Management | GREY | not scheduled (HV-020) |
| Timecode Setup page | Timecode | GREY | not planned |
| Streaming (Beatport/Beatsource) | Streaming | GREY | not planned (offline gig laptop) |
| Broadcasting page | Broadcasting | GREY | not scheduled (HV-160) |
| Match to NI hardware mixers; Fullscreen Resolution; usage-data radio | Global Settings | GREY | not planned |
| Written to File Tags: Open Key choices | Analyze Options | GREY | never (HV-050, no tag writes) |
| Traktor mod-pack effects in the FX list | Effects | GREY | not scheduled |

## C. MISSING (for V1+ REQ to turn into rows, ranked by size)
| Item | Size | Note |
|---|---|---|
| Overview Stripe Cue/Grid visibility lists | XS | choice lists exist in code; verify live on the Yoga |
| Load as Track (Shift + drag-drop) behaviour | XS | labels exist; verify behaviour |
| Beatport "Results Retrieved" | XS | only with Beatport |
| Advanced Tabs 2x2 (Track Decks) | S | X1 habits touch it |
| Pioneer CDJ-3000 page, Nudging Sensitivity | S | user has no CDJ; ask first |
| Effects Send routing with FX Return/Send inputs | M | one feature behind 3 grey items |
| External Sync (Link, MIDI clock) | M-L | feature |
| Save created Loops and Samples | M | Loop Recorder file writing |
| Timecode, Remix Decks, Streaming, Broadcasting | L each | features, not settings |

## D. Not checked
Yoga frames; Mixer/master block at ui_master (one disabled block, reasons present for the recorder source choices); the other 188 HV-078 rows (all WORKS per DEV3, not redone).
