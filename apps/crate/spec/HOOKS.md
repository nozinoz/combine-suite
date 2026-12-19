# Crate screenshot hooks (CRATE_SHOT_*)

All hooks work only with `crate.exe --screenshot <png>` (1440x800) on a throwaway library; none is read in a normal run. A COPY of a library goes in
`CRATE_LIBRARY`/the usual library argument; the music files are never touched.

## Pages
| Variable | Shows |
|---|---|
| `CRATE_SHOT_PAGE_HOME` / `_IMPORT` / `_GETMUSIC` / `_ORGANISE` / `_GIGS` / `_EXPORT` / `_PREFS` / `_RECORDINGS` | that rail page (Library is the default) |
| `CRATE_SHOT_PAGE_SETUP=1` with `CRATE_SHOT_SETUP_STEP=<0..6>` (0-based: 5 = step 6, 6 = step 7) | the Import setup guide at that step |
| `CRATE_SHOT_GM_TAB=<0\|1>` | Get music: 0 Search results, 1 Downloads |
| `CRATE_SHOT_PICK=<n>` | picks the n-th song (track panel) |
| `CRATE_SHOT_SCROLL=<px>` | page scrolled down |
| `CRATE_SHOT_RAIL_ALL=1`, `CRATE_SHOT_RAIL_MENU=1`, `CRATE_SHOT_RAIL_DLG=1` | rail with every item; the rail's right-click menu; its customise dialog |

## Chrome and states
| Variable | Shows |
|---|---|
| `CRATE_SHOT_LIVE=1` | the red "DECKS live" pill |
| `CRATE_SHOT_LASTIMPORT=1` (alias `CRATE_SHOT_FOOTER=1`) | the sample import (3,311 of 3,311, 14 unverified, backup 27 Nov 13:02) in the footer and on Home |
| `CRATE_SHOT_LIBFACTS=1` | Home Library card with 14 unverified / 3 missing |
| `CRATE_SHOT_INBOX=1` | Inbox arrivals filled |
| `CRATE_SHOT_COLOURS=1` | first songs marked with the palette colours |

## Library
| Variable | Shows |
|---|---|
| `CRATE_SHOT_TRACK_MENU=1` or `=ticked` | the right-click menu on the first song / on two ticked songs |

## Editor
| Variable | Shows |
|---|---|
| `CRATE_SHOT_EDITOR=empty` | Editor with no file and no cues (EmptyStates); add `CRATE_SHOT_EDITOR_TAB=cues` for the Cue points tab empty state (EMP-020) |
| `CRATE_SHOT_EDITOR_FIELDS=1` | with `CRATE_SHOT_EDITOR=1` `CRATE_SHOT_EDITOR_TAB=info`: Composer "A. Composer", Colour "Amber", Grouping "Warm-up", Tags "vocal, groovy, sunset" filled and Genre "Deep house" edited, so the amber border and dot show (EDT-053, EDT-054) |
| `CRATE_SHOT_EDITOR=loaded` | first song gets a sample grid and four sample cues (written into the throwaway library only) |
| `CRATE_SHOT_EDITOR=cues` | opens on the Cue points tab |
| `CRATE_SHOT_EDITOR_TAB=<track info\|beat grid\|cue points\|loops\|format>` | the tab |
| `CRATE_SHOT_EDITOR_SPECTRAL=1` | the Spectral view on (EDT-028/038), with the synthetic waveform data |
| `CRATE_SHOT_EDITOR_WAVE=1` | a finished synthetic 6 min waveform, so the grid, cue and loop tools are live (no "Reading the fileâ€¦") |
| `CRATE_SHOT_TAGDLG=1` | the Write tags to file dialog with sample changes |

## Library views, selection bar, colours, import check (each line is the whole environment; an EMPTY library gets the repository's 267-song sample collection by itself, so no import step is needed)
| State | Environment |
|---|---|
| Library in List / Columns / Covers / Grouped view | `CRATE_SHOT_VIEW=list` / `columns` / `covers` / `grouped` |
| Library with the first songs colour-marked | `CRATE_SHOT_COLOURS=1` |
| Library with three songs ticked: the selection bar ("3 selected", "Add to a gig list", "Clear") | `CRATE_SHOT_SELBAR=1` |
| The same with the "Add to a gig list" dialog open (a sample gig, slot A and its list are made) | `CRATE_SHOT_ADDGIG=1` |
| Rail customise dialog with every item switched on ("Everything is in the rail") | `CRATE_SHOT_RAIL_ALL=1` (implies `CRATE_SHOT_RAIL_DLG=1`) |
| Import page with the Check panel of a source (traktor reads the sample collection for real) | `CRATE_SHOT_IMPORT_CHECK=usb` / `rekordbox` / `virtualdj` / `serato` / `mixxx` / `traktor` (implies the Import page) |
| Preferences page scrolled down (the page is about 300 px longer than the window) | `CRATE_SHOT_PAGE_PREFS=1` `CRATE_SHOT_SCROLL=300` |
| Editor on any tab with a finished waveform and a sample grid (the Beat grid tab shows) | `CRATE_SHOT_EDITOR=1` `CRATE_SHOT_EDITOR_TAB=info` (or `format`, `loops`, `cues`, `grid`); also implied for `CRATE_SHOT_TAGDLG=1` |

## Gigs: exact sets (the hooks imply what they need; each line is the whole environment for that state, 1 = any value)
A hook that needs others now sets them itself (GIG_LIST, GIGCOPY, GIG_DIALOG=times|rules|add imply GIG_OPEN; TICKPICK implies TICKMENU implies TICKS implies GIG_LIST; every GIG_* hook implies GIGS and PAGE_GIGS), so one variable is enough.

| State | Environment |
|---|---|
| Gigs library: cards of upcoming, past, undated and the Blank template; right panel shows the selected past card | `CRATE_SHOT_PAGE_GIGS=1` |
| Library with a saved template "Sample night" | `CRATE_SHOT_GIG_TEMPLATE=1` |
| Gig open in its tab, empty slots (3 slots, no times) | `CRATE_SHOT_GIG_OPEN=1` |
| Gig open, slot A with a track list of 4 made-up tracks, slots timed 19:00-23:00 / 23:00-03:00 / 03:00-07:00, Gig check panel with 5 to fix | `CRATE_SHOT_GIG_LIST=1` |
| Two tracks ticked, a second list "Sample list 2" | `CRATE_SHOT_GIG_TICKS=1` |
| The ticked-tracks right-click menu open | `CRATE_SHOT_GIG_TICKMENU=1` |
| The menu with the "Move to another list" picker open | `CRATE_SHOT_GIG_TICKPICK=1` |
| Gig library copy card finished (sample: 6 days ago, 7.6 GB) | `CRATE_SHOT_GIGCOPY=1` |
| Change times dialog | `CRATE_SHOT_GIG_DIALOG=times` |
| Rules dialog | `CRATE_SHOT_GIG_DIALOG=rules` |
| Add songs picker | `CRATE_SHOT_GIG_DIALOG=add` |
| New gig dialog (basis: the past gig; scroll the dialog if the window is short) | `CRATE_SHOT_GIG_DIALOG=new` |
| New gig dialog with the basis' track lists to copy | `CRATE_SHOT_GIG_DIALOG=new` and `CRATE_SHOT_GIG_PASTLIST=1` |
| Played-gig profile (the past gig, with its notes panel) | `CRATE_SHOT_GIG_PLAYED=1` |

## Import / Organise
| Variable | Shows |
|---|---|
| `CRATE_SHOT_IMPORT=<collection.nml copy>` | imports it before the first frame |
| `CRATE_SHOT_SCAN=<collection.nml copy>` | starts the Import page check |
| `CRATE_SHOT_SERATO=<_Serato_ folder copy>`, `CRATE_SHOT_OTHER=<list or rekordbox xml>`, `CRATE_SHOT_MIXXX=<mixxxdb copy>` | those sources read at once |
| `CRATE_SHOT_GRIDS_ASK=1` | the "grids already in Crate" question |
| `CRATE_SHOT_ORGANISE_SAMPLE=1` | Organise starts with the board's sample rules |

## Mashup, Organise, Import sources (each line is the whole environment for that state)
| State | Environment |
|---|---|
| Mashup page, the board's sample (two tracks, synthetic stems, Volume tool, clip 9 selected) | `CRATE_SHOT_PAGE_MASHUP=1` `CRATE_SHOT_MASHUP_SAMPLE=1` |
| Same with the Select tool / the Split tool | add `CRATE_SHOT_MASHUP_TOOL=select` / `CRATE_SHOT_MASHUP_TOOL=split` |
| Same with the card that follows a render (green "After Render") | add `CRATE_SHOT_MASHUP_RENDERED=1` |
| Mashup page with nothing on it (empty state) | `CRATE_SHOT_PAGE_MASHUP=1` |
| Organise with Smart playlist, MyTag and the Related card (for the selected song) and the To play / Palettes panel | `CRATE_SHOT_PAGE_ORGANISE=1` |
| Same with a To play list of four songs | add `CRATE_SHOT_TOPLAY=1` |
| rekordbox XML / VirtualDJ database / rekordbox library read at once | `CRATE_SHOT_OTHER=<file>` (xml) |

| Editor in audio-edit mode (a synthetic 6 min song, four history steps, a selection from 30 % to 55 %) | `CRATE_SHOT_EDITOR=1` `CRATE_SHOT_EDITOR_AUDIO=1` (open the Editor as for the other Editor hooks) |
| Import page with the Check panel of a source, the board's sample facts (3,311 songs, 1,258 already in Crate, 14 lists); nothing is read | `CRATE_SHOT_PAGE_IMPORT=1` `CRATE_SHOT_IMPORT_CHECK=usb` (or `rekordbox`, `virtualdj`, `serato`, `mixxx`, `traktor`) |
| Import setup step 6, "Copying and checking" mid-run / finished | `CRATE_SHOT_PAGE_SETUP=1` `CRATE_SHOT_SETUP_STEP=6` `CRATE_SHOT_SETUP_COPY=mid` (or `done`) |
| Import Source card as the board draws it: every source found, badges "plugged in" / "installed", board subtitles (IMP-013..019) | `CRATE_SHOT_PAGE_IMPORT=1` `CRATE_SHOT_FIXTURE=1` |

Not reachable by a hook because the feature is not built: Want list, Devices, Soulseek search (ruled "Inbox watch now, native client later").

# Crate screenshot hooks (CRATE_SHOT_*)

All hooks work only with `crate.exe --screenshot <png>` (1440x800) on a throwaway library; none is read in a normal run. A COPY of a library goes in
`CRATE_LIBRARY`/the usual library argument; the music files are never touched.

## Pages
| Variable | Shows |
|---|---|
| `CRATE_SHOT_PAGE_HOME` / `_IMPORT` / `_GETMUSIC` / `_ORGANISE` / `_GIGS` / `_EXPORT` / `_PREFS` / `_RECORDINGS` | that rail page (Library is the default) |
| `CRATE_SHOT_PAGE_SETUP=1` with `CRATE_SHOT_SETUP_STEP=<0..6>` (0-based: 5 = step 6, 6 = step 7) | the Import setup guide at that step |
| `CRATE_SHOT_GM_TAB=<0\|1>` | Get music: 0 Search results, 1 Downloads |
| `CRATE_SHOT_PICK=<n>` | picks the n-th song (track panel) |
| `CRATE_SHOT_SCROLL=<px>` | page scrolled down |
| `CRATE_SHOT_RAIL_ALL=1`, `CRATE_SHOT_RAIL_MENU=1`, `CRATE_SHOT_RAIL_DLG=1` | rail with every item; the rail's right-click menu; its customise dialog |

## Chrome and states
| Variable | Shows |
|---|---|
| `CRATE_SHOT_LIVE=1` | the red "DECKS live" pill |
| `CRATE_SHOT_LASTIMPORT=1` (alias `CRATE_SHOT_FOOTER=1`) | the sample import (3,311 of 3,311, 14 unverified, backup 27 Nov 13:02) in the footer and on Home |
| `CRATE_SHOT_LIBFACTS=1` | Home Library card with 14 unverified / 3 missing |
| `CRATE_SHOT_INBOX=1` | Inbox arrivals filled |
| `CRATE_SHOT_COLOURS=1` | first songs marked with the palette colours |

## Library
| Variable | Shows |
|---|---|
| `CRATE_SHOT_TRACK_MENU=1` or `=ticked` | the right-click menu on the first song / on two ticked songs |

## Editor
| Variable | Shows |
|---|---|
| `CRATE_SHOT_EDITOR=empty` | Editor with no file and no cues (EmptyStates) |
| `CRATE_SHOT_EDITOR=loaded` | first song gets a sample grid and four sample cues (written into the throwaway library only) |
| `CRATE_SHOT_EDITOR=cues` | opens on the Cue points tab |
| `CRATE_SHOT_EDITOR_TAB=<track info\|beat grid\|cue points\|loops\|format>` | the tab |
| `CRATE_SHOT_EDITOR_WAVE=1` | a finished synthetic 6 min waveform, so the grid, cue and loop tools are live (no "Reading the fileâ€¦") |
| `CRATE_SHOT_TAGDLG=1` | the Write tags to file dialog with sample changes |

## Library views, selection bar, colours, import check (each line is the whole environment; an EMPTY library gets the repository's 267-song sample collection by itself, so no import step is needed)
| State | Environment |
|---|---|
| Library in List / Columns / Covers / Grouped view | `CRATE_SHOT_VIEW=list` / `columns` / `covers` / `grouped` |
| Library with the first songs colour-marked | `CRATE_SHOT_COLOURS=1` |
| Library with three songs ticked: the selection bar ("3 selected", "Add to a gig list", "Clear") | `CRATE_SHOT_SELBAR=1` |
| The same with the "Add to a gig list" dialog open (a sample gig, slot A and its list are made) | `CRATE_SHOT_ADDGIG=1` |
| Rail customise dialog with every item switched on ("Everything is in the rail") | `CRATE_SHOT_RAIL_ALL=1` (implies `CRATE_SHOT_RAIL_DLG=1`) |
| Import page with the Check panel of a source (traktor reads the sample collection for real) | `CRATE_SHOT_IMPORT_CHECK=usb` / `rekordbox` / `virtualdj` / `serato` / `mixxx` / `traktor` (implies the Import page) |
| Preferences page scrolled down (the page is about 300 px longer than the window) | `CRATE_SHOT_PAGE_PREFS=1` `CRATE_SHOT_SCROLL=300` |
| Editor on any tab with a finished waveform and a sample grid (the Beat grid tab shows) | `CRATE_SHOT_EDITOR=1` `CRATE_SHOT_EDITOR_TAB=info` (or `format`, `loops`, `cues`, `grid`); also implied for `CRATE_SHOT_TAGDLG=1` |

## Gigs: exact sets (the hooks imply what they need; each line is the whole environment for that state, 1 = any value)
A hook that needs others now sets them itself (GIG_LIST, GIGCOPY, GIG_DIALOG=times|rules|add imply GIG_OPEN; TICKPICK implies TICKMENU implies TICKS implies GIG_LIST; every GIG_* hook implies GIGS and PAGE_GIGS), so one variable is enough.

| State | Environment |
|---|---|
| Gigs library: cards of upcoming, past, undated and the Blank template; right panel shows the selected past card | `CRATE_SHOT_PAGE_GIGS=1` |
| Library with a saved template "Sample night" | `CRATE_SHOT_GIG_TEMPLATE=1` |
| Gig open in its tab, empty slots (3 slots, no times) | `CRATE_SHOT_GIG_OPEN=1` |
| Gig open, slot A with a track list of 4 made-up tracks, slots timed 19:00-23:00 / 23:00-03:00 / 03:00-07:00, Gig check panel with 5 to fix | `CRATE_SHOT_GIG_LIST=1` |
| Two tracks ticked, a second list "Sample list 2" | `CRATE_SHOT_GIG_TICKS=1` |
| The ticked-tracks right-click menu open | `CRATE_SHOT_GIG_TICKMENU=1` |
| The menu with the "Move to another list" picker open | `CRATE_SHOT_GIG_TICKPICK=1` |
| Gig library copy card finished (sample: 6 days ago, 7.6 GB) | `CRATE_SHOT_GIGCOPY=1` |
| Change times dialog | `CRATE_SHOT_GIG_DIALOG=times` |
| Rules dialog | `CRATE_SHOT_GIG_DIALOG=rules` |
| Add songs picker | `CRATE_SHOT_GIG_DIALOG=add` |
| New gig dialog (basis: the past gig; scroll the dialog if the window is short) | `CRATE_SHOT_GIG_DIALOG=new` |
| New gig dialog with the basis' track lists to copy | `CRATE_SHOT_GIG_DIALOG=new` and `CRATE_SHOT_GIG_PASTLIST=1` |
| Played-gig profile (the past gig, with its notes panel) | `CRATE_SHOT_GIG_PLAYED=1` |

## Import / Organise
| Variable | Shows |
|---|---|
| `CRATE_SHOT_IMPORT=<collection.nml copy>` | imports it before the first frame |
| `CRATE_SHOT_SCAN=<collection.nml copy>` | starts the Import page check |
| `CRATE_SHOT_SERATO=<_Serato_ folder copy>`, `CRATE_SHOT_OTHER=<list or rekordbox xml>`, `CRATE_SHOT_MIXXX=<mixxxdb copy>` | those sources read at once |
| `CRATE_SHOT_GRIDS_ASK=1` | the "grids already in Crate" question |
| `CRATE_SHOT_ORGANISE_SAMPLE=1` | Organise starts with the board's sample rules |

## Mashup, Organise, Import sources (each line is the whole environment for that state)
| State | Environment |
|---|---|
| Mashup page, the board's sample (two tracks, synthetic stems, Volume tool, clip 9 selected) | `CRATE_SHOT_PAGE_MASHUP=1` `CRATE_SHOT_MASHUP_SAMPLE=1` |
| Same with the Select tool / the Split tool | add `CRATE_SHOT_MASHUP_TOOL=select` / `CRATE_SHOT_MASHUP_TOOL=split` |
| Same with the card that follows a render (green "After Render") | add `CRATE_SHOT_MASHUP_RENDERED=1` |
| Mashup page with nothing on it (empty state) | `CRATE_SHOT_PAGE_MASHUP=1` |
| Organise with Smart playlist, MyTag and the Related card (for the selected song) and the To play / Palettes panel | `CRATE_SHOT_PAGE_ORGANISE=1` |
| Same with a To play list of four songs | add `CRATE_SHOT_TOPLAY=1` |
| rekordbox XML / VirtualDJ database / rekordbox library read at once | `CRATE_SHOT_OTHER=<file>` (xml) |

| Editor in audio-edit mode (a synthetic 6 min song, four history steps, a selection from 30 % to 55 %) | `CRATE_SHOT_EDITOR=1` `CRATE_SHOT_EDITOR_AUDIO=1` (open the Editor as for the other Editor hooks) |
| Import page with the Check panel of a source, the board's sample facts (3,311 songs, 1,258 already in Crate, 14 lists); nothing is read | `CRATE_SHOT_PAGE_IMPORT=1` `CRATE_SHOT_IMPORT_CHECK=usb` (or `rekordbox`, `virtualdj`, `serato`, `mixxx`, `traktor`) |
| Import setup step 6, "Copying and checking" mid-run / finished | `CRATE_SHOT_PAGE_SETUP=1` `CRATE_SHOT_SETUP_STEP=6` `CRATE_SHOT_SETUP_COPY=mid` (or `done`) |

Not reachable by a hook because the feature is not built: Want list, Devices, Soulseek search (ruled "Inbox watch now, native client later").

## Added by DEV4 (not-checkable rows)
| Shows | Hook |
|---|---|
| Import check with the board's lists and counts per source (IMP-028..030, 032..034); `other` is the "Something else" source (IMP-049, 077) | `CRATE_SHOT_IMPORT_CHECK=usb\|rekordbox\|serato\|virtualdj\|mixxx\|other` |
| Import with "Use the files where they are" picked, the USB amber note (IMP-040) | `CRATE_SHOT_IMPORT_CHECK=usb` + `CRATE_SHOT_IMPORT_INPLACE=1` |
| Traktor and Mixxx count as installed: green "installed" badges (IMP-016, 018) | `CRATE_SHOT_IMPORT_CHECK=usb` + `CRATE_SHOT_FIXTURE=1` |
| Traktor and Mixxx count as installed: green "installed" badges (IMP-016, 018) | `CRATE_SHOT_IMPORT_CHECK=usb` + `CRATE_SHOT_SOURCES_FOUND=1` |
| Setup step 1 with the board's four places (IS1-021..024) and step 5 with the board's plan rows (IS5-022, 024, 025); nothing is scanned | `CRATE_SHOT_PAGE_SETUP=1` `CRATE_SHOT_SETUP_BOARD=1` `CRATE_SHOT_SETUP_STEP=0` (or `4`) |
| Setup step 6 in the finished state the board draws (3,311 of 3,311 tracks, 98.4 GB, all verified); no copy is run (IS6) | `CRATE_SHOT_PAGE_SETUP=1` `CRATE_SHOT_SETUP_STEP=5` `CRATE_SHOT_SETUP_COPYDONE=1` |
| Right panels collapsed to the strip with the vertical label (SYS-042) | `CRATE_SHOT_PANEL_CLOSED=1` on any page with a panel |
| Mashup lanes scrolled so Track 12 Bass and Other show (MSH-038, 039); the wheel over the lanes does the same | `CRATE_SHOT_PAGE_MASHUP=1` `CRATE_SHOT_MASHUP_SAMPLE=1` `CRATE_SHOT_MASHUP_LANES=<px>` |
| Mashup right panel scrolled so the green Render card shows whole (MSH-052) | `CRATE_SHOT_MASHUP_RENDERED=1` `CRATE_SHOT_MASHUP_SCROLL=<px>` |

## Added by DEV3 for the not-checkable rows (see NOT-CHECKABLE-DEV3.md)

| State | Env |
|---|---|
| Editor audio mode with the effect picked (EDT-094, 096..103) | `CRATE_SHOT_EDITOR=1` `CRATE_SHOT_EDITOR_AUDIO=1` `CRATE_SHOT_EDITOR_EFFECT=<Fade in\|Fade out\|Normalise\|Gain\|Tempo\|Pitch\|Reverse\|Noise reduction\|De-click\|Spectral repair>` |
| Editor Format tab with a preset picked (EDT-086: 4 = Custom) | `CRATE_SHOT_EDITOR=1` `CRATE_SHOT_EDITOR_TAB=format` `CRATE_SHOT_EDITOR_PRESET=<0..4>` |
| Editor with the playhead at a time (EDT-026) | `CRATE_SHOT_EDITOR=1` `CRATE_SHOT_EDITOR_TAB=loops` `CRATE_SHOT_EDITOR_HEAD=288000` |
| Editor Track info with Composer / Colour / Grouping / Tags and an edited Genre (EDT-053, 054) | `CRATE_SHOT_EDITOR=1` `CRATE_SHOT_EDITOR_TAB=info` `CRATE_SHOT_EDITOR_FIELDS=1` |
| Library search with chips (LIB-020, 026) | `CRATE_SHOT_SEARCH="bpm:120-128 key:8A"` |
| Columns view with a Genre and a Key value selected (LIB-055) | `CRATE_SHOT_VIEW=columns` `CRATE_SHOT_COLUMNS_PICK=1` |
| First song with a tempo and a key picked (Related, Covers outline, Grouped selection, track panel) | `CRATE_SHOT_PICK=data` |
| Track panel waveform preview filled (LIB-068) | `CRATE_SHOT_PANEL_WAVE=1` |
| MyTag with the board's seven tags (ORG-017) | `CRATE_SHOT_MYTAG_SAMPLE=1` |

## Batch 3 (DEV4): rows with no click driver: row -> named unit test -> screenshot hook
The tests drive the same model functions the clicks and drags call (`Project::move_clip`, `trim_left`, `trim_right`, `split`, `add_point`, `remove_point`, `mashup::render_into_library`); the hook shows the page after that action. Run a test with `cargo test --release <name>`.

| Row | Unit test | Hook (after the action) |
|---|---|---|
| GET-027..031 Downloads rows, dimmed: the board's five sample rows (not transfers: no Soulseek engine; a dimmed note says so) | - | `CRATE_SHOT_PAGE_GETMUSIC=1` `CRATE_SHOT_GM_TAB=1` `CRATE_SHOT_FIXTURE=1` |
| IS7-022 "Open the Library" closes the guide and opens the Library | `is7_022_open_the_library_ends_the_guide_on_the_library_page` (src/app/setup_page.rs) | `CRATE_SHOT_SETUP_OPENED=1` (runs the button's own `setup_open_library`; the Library page is drawn) |
| MSH-019 block moved / edge trimmed (trim, not stretch) | `msh_019_dragging_moves_a_block_and_the_edges_trim_without_stretching` (src/mashup.rs) | `CRATE_SHOT_PAGE_MASHUP=1` `CRATE_SHOT_MASHUP_SAMPLE=1` `CRATE_SHOT_MASHUP_TOOL=select` `CRATE_SHOT_MASHUP_AFTER=move` or `trim` (selected block: Track 12 vocals) |
| MSH-022 split at a bar | `splitting_a_block_cuts_it_at_the_bar_and_keeps_the_music_in_place` (src/mashup.rs, existing) | same, `CRATE_SHOT_MASHUP_TOOL=split` `CRATE_SHOT_MASHUP_AFTER=split` |
| MSH-026 point added / removed | `msh_026_a_point_is_added_in_order_and_removed_and_the_curve_follows` (src/mashup.rs) | same, `CRATE_SHOT_MASHUP_AFTER=point_add` or `point_remove` (default tool is Volume) |
| MSH-058 rendered track listed in the Library as an ordinary track | `msh_058_the_render_is_listed_in_the_library_as_an_ordinary_track` (src/mashup.rs) | `CRATE_SHOT_FIXTURE=1` `CRATE_SHOT_MASHUP_LIBRARY=1` (renders the sample project into the shot library, opens the Library: "Sample track 03 x Sample track 12 (Mashup)" in the list) |
| MSH-059 project is not in an export (and in no Library list) | `msh_059_a_mashup_project_is_not_in_the_library_or_in_an_export` (src/mashup.rs): saves a project, renders, exports All music, checks the project file/name is absent | - (absence: no screenshot can show it) |

## Batch 5 (DEV4)
| Shows | Hook / test |
|---|---|
| Get music with the board's sample data: tabs "Search results Â· 5" / "Downloads Â· 5", the click-wording notes (GET-010/011), query "Sample track 12" and the green "Soulseek: connected" pill (GET-012), the five results with the first selected, green FLAC quality, checked / not checked pills (GET-014..020), the "Result options" menu next to the selected row, which follows a click and closes on an item (GET-021..024). Dimmed sample rows; nothing is real | `CRATE_SHOT_PAGE_GETMUSIC=1` `CRATE_SHOT_FIXTURE=1` (tab 0 is the default; `CRATE_SHOT_GM_ROW=<0..4>` picks the selected row) |
| Downloads tab: the five sample rows, the first selected, its "Download options" menu (Downloading rows 0 and 3, Queued row 1, Done row 2, Failed row 4 each have their own list, GET-032..036); the right panel "2 active" with the cards "Sample track 11 64%" and "Sample track 12 queued (place 3)" (GET-037..039) | as above plus `CRATE_SHOT_GM_TAB=1`; `CRATE_SHOT_GM_ROW=<0..4>` |
| The System board's reference sheet: three cards Colour, Type space shape, Controls, built from theme.rs tokens and the app's own buttons, pills, switch and input; the main area only, no rail tile leads to it (SYS-003..040) | `CRATE_SHOT_VIEW=system` |
| SYS-041 behaviours, each checked on the real screens | collapse to the 40 px strip: any page with a panel, `CRATE_SHOT_PANEL_CLOSED=1`; Ctrl+B and the "â€º" button: `CRATE_SHOT_PANEL_CLOSED=1` shows the result of either; rail order Home first and Prefs last with "Edit Â· View": any page's rail; right-click customise: `CRATE_SHOT_RAIL_MENU=1` / `CRATE_SHOT_RAIL_DLG=1` (CustomiseRail board) |
## Gigs, Export, Recordings: board-sample states (DEV1, 3 Dec)
The made-up gig fixture now carries the board's night: "Sample wedding and party" (Upcoming Â· 6 Dec, Sample venue, From template: Wedding) with four timed slots Warm-up 12:00-15:00, Afternoon 15:00-19:00, Evening 19:00-23:00, Peak time 23:00-03:00 (15 h), list "Party opener" (and "Closer"); past gigs "Martin and Jenna's wedding" (22 Nov, Wedding) and "Sample venue night" (8 Nov, Club night). `CRATE_SHOT_PAGE_GIGS=1` alone makes the fixture and selects the past card ("Martin and Jenna's wedding") for the right panel; the open-gig hooks pick the upcoming gig.
`CRATE_SHOT_FOOTER=1` / `CRATE_SHOT_LASTIMPORT=1` show the sample backup time "27 Nov 13:02" as written (no time-zone shift).
| State | Environment |
|---|---|
| Slot name being renamed (second slot, blue border and caret) | `CRATE_SHOT_GIG_SLOTRENAME=1` |
| Slot menu open (second slot) | `CRATE_SHOT_GIG_SLOTMENU=1` |
| Export page with the sample gig opened in What and its playlist ticked (preview box, Won't carry over card, fits pill) | `CRATE_SHOT_EXPORT_GIG=1` |
| Export format 0..5 (Traktor, Serato, rekordbox, VirtualDJ, Mixxx, Other) | `CRATE_SHOT_EXPORT_FORMAT=<n>` |
| Export Presets menu open / folder chosen (C:\GigExports\6 Dec) / stems box on / tag box on | `CRATE_SHOT_EXPORT_PRESETS=1` / `_FOLDER=1` / `_STEMS=1` / `_TAG=1` |
| Recordings page with the board's three recordings, the first picked, five sample tracks | `CRATE_SHOT_PAGE_RECORDINGS=1` `CRATE_SHOT_RECORDINGS=1` |
| Gig open with the board's sample Gig check from real data: 4 tracks unanalysed, short lists, key clash at Evening to Peak time (8A into 3B), stems ready for 52 tracks, files present | `CRATE_SHOT_FIXTURE=1` |
| Any screen at the boards' preview size (test renders only) | add `CRATE_SHOT_SIZE=1920x1080` (default 1440x800) |
| Gigs library page with the board's two upcoming cards (wedding "5 to fix", Club night 6 h "ready"), saved templates Wedding / Club night / Birthday, the Gig check from real data | `CRATE_SHOT_PAGE_GIGS=1` (alone) |
| New gig dialog on the board's choice: Wedding picked with its check mark, details "Sample party" / "20 Dec" / "Sample venue" | `CRATE_SHOT_GIG_DIALOG=new` (saved templates are seeded) or `CRATE_SHOT_GIG_TEMPLATES=1` |
| Gig open with a second open gig tab (Club night Â· 13 Dec) | `CRATE_SHOT_GIG_TABS=1` |
| From rules dialog on Evening, rule box with the board's rule (chips, canonical text, match pill) / with a bad rule | `CRATE_SHOT_GIG_DIALOG=rules` `CRATE_SHOT_GIG_RULE=1` / `=bad` |
| Change times dialog with a bad time (field outlined) | `CRATE_SHOT_GIG_DIALOG=times` `CRATE_SHOT_GIG_TIMES=bad` |
| Gig library copy card: copying 84 of 212 / copied 212 of 212 / copied 208 of 212, 4 not on disk | `CRATE_SHOT_GIGCOPY_STATE=mid` / `done` / `partial` |
| Export: the board's stick "E:\ Gig stick (exFAT, 18 GB free)" (Serato then defaults to it) | `CRATE_SHOT_EXPORT_STICK=1` (combine with `CRATE_SHOT_EXPORT_FORMAT=2`: rekordbox then defaults to the stick and a folder, EXP-026) |
| Export with sample Playlists (Warm-up 42, Prep 17) and Smart playlists | `CRATE_SHOT_EXPORT_GIG=1` |
| Played profile (GigProfile) | `CRATE_SHOT_GIG_PLAYED=1` (implies the gig lists) |
| Gig check with "1 track in two lists" (Sample track 12 in Party opener and Closer) | `CRATE_SHOT_FIXTURE=1` |

Rows that are behaviour, not a picture, and the unit test that holds each (`cargo test <name>`):
GAD-016/030 `add_songs` + `gigs::tests::removing_and_moving_tracks_changes_the_gig_lists_only_and_keeps_the_order`; GCF-047/048 `gigs::tests::the_gig_check_has_only_rows_with_real_data_worded_as_the_board_words_them_and_does_not_depend_on_how_lists_are_shown`; GMV-009 `gigs::tests::removing_and_moving_tracks_changes_the_gig_lists_only_and_keeps_the_order`; GCP-008 `gigs::tests::a_finished_gig_copy_is_remembered_with_its_date_and_size_and_a_later_one_replaces_it` and `gigcopy::tests`; GRL-014 `rules::tests::a_rule_is_read_like_the_search_box_and_a_bad_one_has_a_problem_and_no_chips`; GTM-013 `gigs::tests::times_are_read_and_shown_and_a_change_moves_the_later_slots_with_it`.
Hook states now on the board's slots (checker 2): `CRATE_SHOT_GIG_SLOTRENAME=1` renames Warm-up; `CRATE_SHOT_GIG_SLOTMENU=1` opens the Evening menu; `CRATE_SHOT_GIG_DIALOG=times` is Evening, ends 23:30; the tick hooks tick Sample tracks 11 and 12 in "Peak hour" (tracks 10 to 13); `CRATE_SHOT_EXPORT_TAG=1` is Traktor; `CRATE_SHOT_EXPORT_GIG=1` computes the Check panel at once (Tracks, Time, "fits" with the stick hook).

## DEV3: Stems and Look-up dimmed fixtures (EDT-029/034..036/040..043/045/049..051/073..080)
- `CRATE_SHOT_EDITOR=1 CRATE_SHOT_EDITOR_STEMS=on` (stems made, view on): four stem lanes in the zoomed section, four 44 px stem strips (bleed, M/S, HP/LP/Gate/Level), "Stems: on" button, the "Stems" tab, the "Stems separated 27 Nov Â· HT-Demucs Â· 16-bit FLAC" line. Add `CRATE_SHOT_EDITOR_TAB=stems` for the five cards. `=off` shows "Stems: off" with the tab and the line; `=working` shows the 62 % progress and "skip ahead (mock)". Everything is dimmed and inert (no stem engine).
- `CRATE_SHOT_EDITOR=1 CRATE_SHOT_EDITOR_TAB=info CRATE_SHOT_EDITOR_LOOKUP=discogs|beatport|musicbrainz`: the source buttons, "Accept all empty fields", the hint, and the dimmed green "âœ“ value" suggestions beside the fields. Dimmed and inert (no online source).

## DEV3: board sample song (EDT-003/022/025/033/067)
- `CRATE_SHOT_EDITOR=1 CRATE_SHOT_EDITOR_SAMPLE=1 [CRATE_SHOT_EDITOR_TAB=cues]`: the song "Sample track 03" if the library has it (else the first song) gets the board's grid (124 BPM, first beat 0:02.0) and cues (1 Intro 0:02.0 bar 1.1, 2 First drop 1:04.0 bar 33.1, 3 Breakdown Fade out, 4 Loop 8 1:08.0 bar 35.1); the playhead goes to 1:06.4 (bar 34.2) and the ruler starts at "bar 33". Cue 3 reads 3:12.0 and the bar the grid gives (the board's "49.1" does not follow from its own 124 BPM grid).
| Get music with the menu closed so every cell shows (GET-015..018) | add `CRATE_SHOT_GM_MENU=0` to the fixture hook |
| GET-020/024 click behaviour | test `get_020_024_a_row_click_opens_its_menu_and_an_item_click_closes_it` (src/app/get_music_fixture.rs; the page calls the same `step`) |
| GET-006 footer (the board's import line and backup) and GET-041 "Want list Â· 7" | the Get music fixture shows both |
| GET-002 the red "DECKS live Â· heavy jobs paused" pill | `CRATE_SHOT_LIVE=1` on any page (the shell, not DEV4) |
## base-nc-DEV1 coverage (DEV1, 3 Dec): every row, hook or test
| Rows | Hook or test |
|---|---|
| EXP-009..011 | `CRATE_SHOT_EXPORT_PRESETS=1` |
| EXP-027 | `CRATE_SHOT_EXPORT_STICK=1` (combine with `CRATE_SHOT_EXPORT_FORMAT=2`: rekordbox then defaults to the stick and a folder, EXP-026) |
| EXP-032, 033 | `CRATE_SHOT_EXPORT_GIG=1` (sample gig, playlists, smart playlists, mashups) |
| EXP-045 | `CRATE_SHOT_EXPORT_TAG=1` (Traktor, with the tag box; the tag writer is not built: dimmed) |
| EXP-047..050 | `CRATE_SHOT_EXPORT_COPY=1` (Serato, "Point at the files where they are") |
| EXP-061, 063..069 | `CRATE_SHOT_EXPORT_GIG=1` (66..68 dimmed by ruling) |
| GAD-001..003, 017, GCP-001/002 | board frames, not app pages: no hook |
| GAD-006..010, 013, 014 | `CRATE_SHOT_ADDGIG=1` + `CRATE_SHOT_BOARD=1` (sample library, Sample tracks 12 and 14 ticked, "2 tracks") |
| GAD-016, 030 | `add_songs::tests::a_tick_box_ticks_and_unticks_one_song_and_the_ticked_songs_feed_the_add`, `..::a_library_song_becomes_a_list_track_and_only_what_is_not_in_the_list_is_added`, `..::songs_added_through_the_store_keep_their_order_and_leave_the_library_alone` |
| GCF-026..035, GVW-024..035, GTK-015, GVW-031 | `CRATE_SHOT_GIG_OPEN=1` (+ `_GIG_SLOTRENAME`, `_GIG_SLOTMENU`, `_FIXTURE`) |
| GCF-047, 048, GMV-009, GRL-014, GTM-013 | named tests listed above |
| GCP-007..010 | `CRATE_SHOT_GIGCOPY_STATE=mid\|done\|partial` |
| GCP-011 | dimmed on the card (no source data yet); no hook |
| GPR-018..025 | `CRATE_SHOT_GIG_PLAYED=1` |
| GRL-015 | DIMMED test: the GigRules board does not draw it (checklist: "not drawn on this board"), so there is nothing to place; no hook. Reason cited: no source board for Fill and freeze |
| GVW-004, GIG-014, GIG-015 | `CRATE_SHOT_GIG_TABS=1` |
| GIG-031..033, NGG-007, 008 | `CRATE_SHOT_PAGE_GIGS=1` / `CRATE_SHOT_GIG_DIALOG=new` (saved templates seeded) |
| REC-008..022 | `CRATE_SHOT_PAGE_RECORDINGS=1 CRATE_SHOT_RECORDINGS=1` |

## DEV3: Library board sample (LIB-013..016, 034..049, 057)
- `CRATE_LIBRARY_DIR=<empty folder> CRATE_SHOT_BOARD=1`: an empty library gets the board's sixteen sample songs (Sample track 01..16 with the board's tempo, key, time, genre, stars, colour and Analysed / Unverified / File missing state; rows 3 and 12 ticked and selected), the two gig lists under Gigs (6 Dec warm-up 42, 6 Dec peak 38), Prep and "Smart: 124-128, 4+ stars" 211. Add `CRATE_SHOT_VIEW=covers` for the board's 12 cards (the real Covers view lists every track; only this hook stops at 12). Always give a throwaway `CRATE_LIBRARY_DIR`: without it the default `C:\CrateLibrary` is used. The "Other devices" rows (LIB-017..019) are HELD and not drawn.

### Batch 6

| Row | Test or hook |
|---|---|
| SYS-003, SYS-019..041 (not SYS-021) | test `sys_003_019_to_041_the_sheet_carries_every_board_text` renders the sheet headless and checks every board text; screenshot `CRATE_SHOT_VIEW=system` |
| PRF-027..029 | `CRATE_SHOT_FIXTURE=1` on Preferences shows the three computers dimmed; real data lists none |
| GET-041 | `CRATE_SHOT_FIXTURE=1` shows "WANT LIST · 7"; real data shows the label without a number, dimmed |
## Fixture states per board (DEV1, 4 Dec, Strategy ruling: two boards that differ only by state get two fixtures)
| Board | Fixture | What it holds |
|---|---|---|
| GigView and every dialog or state drawn over it (GigRules, GigTimes, GigAdd, GigTick, GigMove, slot rename and menu) | `CRATE_SHOT_FIXTURE=gig` (implied by `CRATE_SHOT_GIG_DIALOG=times\|rules\|add`, `_GIG_SLOTRENAME`, `_GIG_SLOTMENU`, `_GIG_TABS`, `_GIGCOPY_STATE`, `_GIG_TICKS`) | the board's nine track lists in their slots; Gig check "4 to fix": 4 tracks unanalysed, Closer short, key clash Evening to Peak time (8A into 3B), 3 tracks without cues in Peak hour; green rows "All 19 files found", "No duplicates across lists", "Stems ready for 52 tracks"; copy card "212 + 40 spares, 7.9 GB" |
| GigCheckFail | `CRATE_SHOT_FIXTURE=gig-fail` (`=1` no longer opens the Gigs page, DEV3 ed57933) | the same night with Sample track 12 in Party opener and Floor fillers ("1 track in two lists") and one file missing (`C:\Music\Deep house\Sample track 21.flac`): "6 to fix" |
| Gigs library | `CRATE_SHOT_PAGE_GIGS=1` | the board's sample figures (16 / 2 / 13 / 1 / 4, Weddings 6, Club nights 7, Private parties 3, hours and track counts, "187 songs played", templates used 6 / 7 / 3) |
| Export, Serato copy off | `CRATE_SHOT_EXPORT_COPY=1` | "Point at the files where they are" picked |
Gig columns are flex 3 : 4 : 4 : 4 by the slots' hours. The slot menu hook now hangs from the Evening header (right-aligned under it); the rename hook is the Warm-up header.
Fixture rows as drawn (Strategy ruling 4 Dec): in the gig fixture the Peak hour rows show 23:00 / 8A / 124 as the board has them (real lists keep their computed times); `CRATE_SHOT_GIG_PLAYED=1` also draws the board's sample played figures (187, 8A, 00:40, 23; the slot pills 47 / 50 / 58 / 68 songs played with quiet / warm / full floor / peak 00:40) dimmed, standing in for the missing play log.
| SYS-021 | test `sys_021_inter_is_embedded_and_is_the_first_body_font`; Inter 4.1 Regular and Medium in assets/fonts (src/inter.rs); `crate::inter::add_to(&mut fonts)` in theme::install is DEV3's one line. Source: Inter-4.1.zip from github.com/rsms/inter tag v4.1, 33,707,794 bytes, SHA-256 9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e (user's yes, 4 Dec) |

## DEV3: unit tests that cover the behaviour rows (named, for the checker)
The full table is in `spec/NOT-CHECKABLE-DEV3.md`. Short list: EDT-OP-001..007 `grid_edit::tests::{nudges_scales_and_shifts_stay_in_range, an_edit_keeps_the_old_grid_as_grid_before_and_gives_the_new_one_frames, halving_then_doubling_in_the_library_restores_the_grid_and_each_edit_keeps_its_before}` and `cue_edit::tests::taps_give_the_tempo_and_a_first_tap_gives_none`; EDT-062 the same `an_edit_keeps_the_old_grid_as_grid_before_...`; EDT-OP-010 `editor_view::tests::markers_give_the_grid_a_tempo_per_part_and_the_beats_still_count_on` and `ed_store::tests::downbeat_trim_gain_and_lock_are_kept_and_read_back`; EDT-OP-012 (lock, downbeat, trim, gain stored) the same ed_store test; EDT-OP-014..021 `cue_edit::tests::*`; EWT-013/014 `tag_write::tests::*`; LIB-056 `columns::tests::a_click_on_a_value_narrows_the_table_and_the_other_columns_and_the_counts_match`; LIB-073 `views::tests::the_panel_state_is_kept_per_library`; RAIL-020/021 `rail::tests::the_rail_is_saved_reordered_switched_and_reset`.
send-DEV1 round (4 Dec): `CRATE_SHOT_GIG_TABS=1` opens the board's third tab (Martin and Jenna's wedding, 22 Nov) beside the sample wedding; `CRATE_SHOT_GIG_PLAYED=1` keeps the wedding as the second tab; `CRATE_SHOT_GIG_DIALOG=add` in the gig fixture lists the board's four sample results (Sample track 12 "in this list", 14, 15, 16); Recordings has the sub line inline and the four buttons right-aligned in the title row.

## Real-data run hooks (DEV1, 4 Dec)
| What | Hook |
|---|---|
| Open Gigs / New gig dialog / Export / Recordings on the library as it is, no made-up data | `CRATE_SHOT_REAL_PAGE=gigs` / `newgig` / `export` / `recordings` |
| One gig made from the library's own first 50 songs, opened in the gig view (add `CRATE_SHOT_REAL_EXPORT=1` to land on Export) | `CRATE_SHOT_REAL_PAGE=realgig` |
The gig view's energy bars now follow the gig's own slots (name, times, colour, length); the board's four-slot look comes from the fixture's slots.

- `CRATE_SHOT_EDITOR_SAMPLE=1` also sets the board's trim (start 0:02, end 5:58) so the overview shows the trim shades and their "start 0:02" / "end 5:58" labels (EDT-019).
- `CRATE_LIBRARY_DIR=<empty dir> CRATE_SHOT_BOARD=1 CRATE_SHOT_PAGE_HOME=1`: Home with the board's Inbox "12 new arrivals", WANT LIST "7 tracks / 2 found, waiting to download / Soulseek search ready" and DEVICES "3 of 4 online / Mini PC 4,020 Â· Carbon 2,870 / Gig laptop offline", their buttons dimmed (HOM-011/013/014). Recently added row 1 is the board's mashup sample (HOM-017; Crate cannot render a mashup, so it is a sample row).
### Real-data run

`cargo test --release real_import_into -- --ignored` with CRATE_REAL_NML (a collection file, read only) and CRATE_REAL_LIB (a fresh library folder) fills a fresh library through write_import; then shoot any screen with CRATE_LIBRARY_DIR set to that folder and no CRATE_SHOT_FIXTURE.
`cargo test --release real_scan_of -- --ignored --nocapture` with CRATE_REAL_SCAN=<folder> scans a music folder through setup_scan::scan (reads only) and prints the count, bytes and time. A folder added to a fresh library for a Setup screen shot: write `add<TAB><folder>` into <library>\setup.txt.
- `CRATE_SHOT_BOARD=1` with `CRATE_SHOT_FIXTURE=gig` `CRATE_SHOT_PAGE_HOME=1`: NEXT GIG card shows the board figures "9 playlists Â· 212 tracks" and "4 things to fix before the gig" (HOM-012).

## Board-state hooks for the delta5 rows (DEV1, 4 Dec)
| Row | Hook (shows what the board draws) |
|---|---|
| EXP-026 | `CRATE_SHOT_EXPORT_FORMAT=2`: rekordbox, the board's stick E:\ Gig stick is present (the format hook now implies `CRATE_SHOT_EXPORT_STICK`), default location "A USB stick and a folder" |
| EXP-049 | `CRATE_SHOT_EXPORT_TAG=nocopy`: Traktor, tag box on, "Copy the music files" off: amber "The tag option needs copied files." (the tag writer is not built: dimmed) |
| GAD-006..011, 015 | `CRATE_SHOT_ADDGIG=1` alone now implies the Library board's sample (Sample tracks 12 and 14 ticked, "2 tracks") |
| GAD-020 | `CRATE_SHOT_GIG_DIALOG=add`: Evening's Party opener is open with Sample track 21 (8A, 124) and 22 (9A, 125) and "+ Add songs"; the picker sits to its right with the four board results |
| GCF-014 | `CRATE_SHOT_FIXTURE=gig`: the strip reads the board's 212 tracks (slot headers 42 / 30 / 48 / 92) |
| GIG-028, 029 | `CRATE_SHOT_PAGE_GIGS=1`: past cards 3 (Birthday, Sample hall, 25 Oct, 112 songs played) and 4 (Garden party, 11 Oct, 60 songs played); no play log yet, so the counts are the board's sample |
| GIG-037 | `CRATE_SHOT_PAGE_GIGS=1`: the selected past card's panel shows "187 songs in 14 h", "Peak time, 71 songs", "8A" (no play log yet: board sample) |
| GPR-030 | `CRATE_SHOT_GIG_PLAYED=1`: Want list "2 added from this gig", Missing at the time "1 track", Gig laptop "copy <day month>, 7.6 GB" (no source data yet: sample) |
| GIG-015 | `CRATE_SHOT_GIG_TABS=1` (third tab Martin and Jenna's wedding Â· 22 Nov, as in earlier round) |
| EMP-019 | Recordings title row: in a narrow window the buttons that do not fit are dropped, the sub line is clipped |

## Not-checkable rows: hooks and named tests (DEV1, 4 Dec)
| Row | Hook or test |
|---|---|
| GAD-016 | `CRATE_SHOT_FIXTURE=gig CRATE_SHOT_GIG_AFTER=add`: the board's "Add 2 tracks" done, Sample tracks 12 and 14 at the end of Party opener; tests `add_songs::tests::a_library_song_becomes_a_list_track_and_only_what_is_not_in_the_list_is_added` |
| GMV-009 | `CRATE_SHOT_FIXTURE=gig CRATE_SHOT_GIG_AFTER=move`: Sample tracks 11 and 12 moved from Peak hour into Late melodic, order kept; test `gigs::tests::removing_and_moving_tracks_changes_the_gig_lists_only_and_keeps_the_order` |
| GCF-047 | test `gigs::tests_more_checks::fix_on_a_missing_file_only_points_crate_at_a_file_and_never_touches_music`; shot `CRATE_SHOT_FIXTURE=gig-fail` |
| GCP-010 | test `gigcopy::tests::the_copy_count_rises_while_the_copy_runs_and_ends_at_the_total`; shot `CRATE_SHOT_GIGCOPY_STATE=mid` |
| EXP-047 | `CRATE_SHOT_EXPORT_GIG=1 CRATE_SHOT_EXPORT_COPY=1` (Serato selected, copy off: amber "Serato keeps cues inside the audio files..." under How; shot name e47, checked 4 Dec) |
| EXP-069 | Traktor: `CRATE_SHOT_EXPORT_FORMAT=0 CRATE_SHOT_EXPORT_STEMS=1 CRATE_SHOT_EXPORT_GIG=1` (Won't-carry row Stems "exported as stem files"); Serato variant ("copied as audio files"): `CRATE_SHOT_EXPORT_FORMAT=1 CRATE_SHOT_EXPORT_STEMS=1 CRATE_SHOT_EXPORT_GIG=1` |
| GIG-014 | `CRATE_SHOT_PAGE_GIGS=1 CRATE_SHOT_GIGS_TAB=1` (Library selected, the sample wedding's tab beside it, not selected) |
| GRL-011 | `CRATE_SHOT_GIG_DIALOG=rules CRATE_SHOT_GIG_RULE=1` (pill "64 tracks Â· 4:10 match", the board's number) |
| GAD-006/008 | `CRATE_SHOT_ADDGIG=1`: the dialog sits at the bottom so the rows (key, BPM, length) of Sample tracks 12 and 14 stay visible |

## Editor after-state hooks (DEV1, 4 Dec): `CRATE_SHOT_EDITOR_AFTER=<ops>` (src/app/editor_after.rs, one dispatch line in app.rs)
Base: `CRATE_SHOT_BOARD=1 CRATE_SHOT_EDITOR=1 CRATE_SHOT_EDITOR_SAMPLE=1 CRATE_SHOT_EDITOR_TAB=grid CRATE_SHOT_EDITOR_WAVE=1 CRATE_SHOT_SIZE=1920x1080` (Sample track 03, grid 124.00 BPM). Each op runs through the same functions the buttons call, on the throwaway library, before the first frame; the Editor then reads the grid back from the library. Ops are comma separated and run in order.
| Row | Hook | After-state |
|---|---|---|
| EDT-OP-002 | `..._AFTER=minus` | BPM input and header read 123.99 |
| EDT-OP-003 | `..._AFTER=plus` | 124.01 |
| EDT-OP-004 | `..._AFTER=set=126.5` | 126.50, grid re-spaced from the first beat |
| EDT-OP-005 | `..._AFTER=tap` | four taps half a second apart: 120.00 |
| EDT-OP-006 | `..._AFTER=half` / `double` / `third` | 62.00 / 248.00 / 82.67 |
| EDT-OP-007 | `..._AFTER=right` / `left` / `right-lot` / `left-lot` | every beat moved by 5 / 50 ms; BPM unchanged |
| EDT-OP-009 | `..._AFTER=downbeat` | beat 2 is beat 1 of a bar; bar labels renumber |
| EDT-OP-012 | `..._AFTER=lock,minus` | "Grid locked" selected, the controls dimmed, BPM still 124.00 (the later ops change nothing) |
| EDT-062, EDT-OP-001 | any grid op above | the new grid is shown; 'grid:before' is in the library, not drawn: test `grid_edit::tests::an_edit_keeps_the_old_grid_as_grid_before_and_gives_the_new_one_frames` and `editor_ops_tests::edt_op_011_...` read it back |
| EDT-OP-010 | `..._AFTER=marker` / `marker=130` | "Set marker" at the beat nearest the playhead (1:06.4): a marker line on the waveform with its tempo ("130.00"), the grid after it spaced by that tempo, "Delete marker" now enabled. The Editor builds markers (ed_store::Markers), so the checklist's DIMMED note is out of date; test `editor_view::tests::markers_give_the_grid_a_tempo_per_part_and_the_beats_still_count_on` |
| EWT-014 | none | no pixels change after a write (the dialog closes); tests `tag_write::tests::a_library_copy_is_backed_up_previewed_and_written_and_a_music_file_is_refused` (backup exists, original untouched) |

## DEV3 hooks, 4 Dec (second round)
| Row | Hook |
|---|---|
| RAIL-020 | `CRATE_SHOT_RAIL_MOVED=1` (customise dialog open, the last movable item dragged to second place; Home stays first, Preferences last) |
| EDT-006 | `CRATE_SHOT_EDITOR=1 CRATE_SHOT_EDITOR_TIP=1` (the "Open in Audacity" tooltip drawn open) |
| ORG-021..025, 028..031 | `CRATE_SHOT_BOARD=1 CRATE_SHOT_PAGE_ORGANISE=1 CRATE_SHOT_TOPLAY=1` (Related 94/91/88/85/80, To play Sample tracks 07/10/13/16) |
| LIB-064 | `CRATE_SHOT_BOARD=1 CRATE_SHOT_VIEW=grouped` (rows 3 and 12 selected) |
| frame times | `CRATE_PERF=1` prints the first three frames' UI time and any frame over 100 ms ("SLOW") to stderr |
| seams for tests (DEV1 writes them) | `CrateApp::with_ctx(&ctx, dir, shot)`, `CrateApp::close_editor()` (Done and Esc), `CrateApp::track_menu_items(..)` (Library menu items; the gig-list items are the Gigs page's own, LIB-RC-005) |

## Phase B hooks (empty states, pre-listen, hover tooltips, editor ops, batch lookup, LAN export)
| State | Hook |
|---|---|
| Empty states across Get music (`EMP-014..017`: `Search results · 0`, `Downloads · 0`, `WANT LIST · 0`, `"Soulseek: not connected"`, `"Search Soulseek for a song"`) and Editor (`CRATE_SHOT_EDITOR=empty`) | `CRATE_SHOT_EMPTY=1` (suppresses fixture seeding and auto-connect) |
| Pre-listen footer bar states without opening an audio device | `CRATE_SHOT_PRELISTEN_STATE=playing` / `paused` / `error` / `locked` |
| Editor `"Open in Audacity"` tooltip rendered at top-level `Order::Tooltip` (`EDT-006`) | `CRATE_SHOT_EDITOR=1 CRATE_SHOT_EDITOR_TIP=1` or `CRATE_SHOT_HOVER=audacity` / `EDT-006` |
| Panel collapse tooltips (`GET-037`, `GCF-038`, `GIG-035`, `IMP-057`, `IS5-031`, `IS6-024`, `IS7-023`, `MSH-044`) | `CRATE_SHOT_HOVER=collapse` or `CRATE_SHOT_HOVER=<ROW_ID>` |
| Editor after-state extensions (`EDT-OP-008`, `011`, `014..021`, `024..027`, `029`) | `CRATE_SHOT_EDITOR_AFTER=<ops>` supporting `drag[=<ms>]`, `reanalyse`, `pad=<1..8>` (selects slot & jumps playhead to cue), `cue-add`, `cue-snap`, `cue-delete`, `cue-rename=<name>`, `cue-type=<cue\|fadein\|fadeout\|loop>`, `cue-colour=<0..5>`, `cue-drag=<ms>`, `loop-in`, `loop-out`, `loop-save`, `trim-start`, `trim-end`, `trim-clear`, `gain=<db>`, `autogain`, `zoom=<4\|8\|16\|32\|64>`, `zoom-in`, `zoom-out` (tested by `app::editor_after::tests::editor_after_ops_cover_grid_drag_cues_loops_trim_gain_and_zoom` and `app::gigs_page::editor_ops_tests::*`) |
| Library batch metadata & art hunt progress banner + review/apply modal | `CRATE_SHOT_LOOKUP_BATCH=1` (seeds offline matched + ambiguous + art sample entries) |
| Export page with `Where::LanDevice` selected, discovered peers (`YOGA`, `Studio-PC`), and right-panel LAN summary + `"Send to YOGA"` action | `CRATE_SHOT_EXPORT_LAN=1` |
| Library inspector phrase markers (`Intro`, `Build`, `Drop`, `Breakdown`, `Outro`) and Mashup Vocal/Bass compatibility badge | `CRATE_SHOT_COMPAT=1` (tested by `analysis::tests::*`, `mashup::tests::*`, `app::mashup_page::tests::*`, `app::track_panel::tests::*`) |

