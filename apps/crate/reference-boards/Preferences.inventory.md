# Preferences: element and behaviour inventory

This list is the checklist DEV3 builds against. The board Preferences.dc.html is the standard: Preferences (settings list at left, all cards shown). Wording is verbatim.

## Shared shell (same on every Crate board)
1. Top bar, 40 px, dark bar colour: dashed square "Crate mark placeholder" (14 px), word "Crate" (Helvetica Neue Light 16 px); right side: red pill (danger) with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta".
2. Left rail, 80 px wide, label "Sections", items in order, each 66x58 icon over 11 px label: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; at the bottom "Edit · View". Selected item here: **Prefs** (selected background, white text); the others in muted text.
3. Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)".


## Left settings list (aside, 260 px, panel colour, right border)
1. Eight rows (36 px); the first is selected (selected background, white text):
   - Harvesta and this library (selected)
   - Pre-listen audio
   - Stems storage
   - Soulseek account
   - Other devices
   - External audio editor
   - Import, export and mashups
   - Library

## Page title bar (64 px)
1. Title "Preferences" (20 px).
2. Subtitle "Crate and Harvesta share one library".
3. Right: primary button "Done".

## Main: two-column grid of 8 cards (all shown at once, static board)
### Card 1 "Harvesta and this library"
1. Sub text "Crate builds and curates your library. Harvesta loads the same library to play from, so a playlist, cue or grid changed in either one is the same everywhere."
2. Row: "Library" (200 px label) / C:\CrateLibrary
3. Row: "Harvesta" / "1.1.1 on this laptop · uses this library" + green pill "connected"
4. Row: "While Harvesta is playing" / switch (on) / grey "heavy jobs pause on their own"

### Card 2 "Pre-listen audio"
1. Sub text "Where Crate plays a track when you press ▶ in the table or the editor. Usually your headphones."
2. Row: "Output" / drop-down (340 px) "Headphones: laptop headphone socket (default) ▾"
3. Row: "Volume" / slider bar (200 px, 60% filled) / "-6 dB"
4. Row: "Check" / small button "Play a test sound"

### Card 3 "Stems storage"
1. Sub text "Stems are never made for every song. You make them yourself. Crate watches the space they use and warns you before C: fills up."
2. Usage bar (10 px high, 64% filled).
3. Grey line "Stems use 38.6 GB of your 60 GB limit · 412 tracks have stems · C: has 410 GB free"
4. Row: "Make stems automatically" / drop-down (160 px) "Never ▾"
5. Row: "Limit for stems" / drop-down "60 GB ▾"
6. Row: "Warn me at" / drop-down "80% of the limit ▾"

### Card 4 "Soulseek account"
1. Sub text "Sign in once and Crate stays connected for Get music. Your password is kept by Windows, not in Crate's files."
2. Row: "User name" / field (240 px) "sample_user"
3. Row: "Connect when Crate starts" / switch (on)
4. Row: "Sharing" / drop-down (240 px) "Share only what you choose ▾"

### Card 5 "Other devices"
1. Sub text "Open another computer's library over your own network, copy tracks between them, and keep chosen playlists in sync. Nothing goes through the internet."
2. Row: "Mini PC" / green pill "online" / grey "4,020 tracks"
3. Row: "Carbon" / green pill "online" / grey "2,870 tracks"
4. Row: "Gig laptop" / plain pill "offline" / grey "syncs when back on your network"

### Card 6 "Import, export and mashups"
1. Sub text "Defaults for Import, Export and Render. You can still change them each time."
2. Row: "Music files on import" / drop-down (300 px) "Copy into the Crate library ▾"
3. Row: "Track already in Crate: cues" / "Keep both ▾"
4. Row: "Track already in Crate: grids" / "Keep mine ▾"
5. Row: "Rendered mashups go to" / "C:\CrateLibrary\Mashups ▾"

### Card 7 "External audio editor"
1. Sub text "Used for "Open in editor" when a job is too big for Crate's built-in editing. Crate never bundles these apps."
2. Row: "After editing, bring the result back as" / drop-down (300 px) "A new file, linked "edited from" ▾"
3. Small button "Find editors already installed on this computer"

### Card 8 "Library"
1. Sub text "How Crate shows things in the library. This changes only what you see: your files and tags are not touched."
2. Row: "Key notation" / drop-down (300 px) "Camelot (default) ▾"
3. Grey line "The same key in each: Camelot 8A · Open Key 1m · Musical Am"

## Behaviour
1. Static board: no script state; the drop-downs and switches are drawn closed, switches shown on where stated above.
