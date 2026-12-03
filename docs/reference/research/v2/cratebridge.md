# CrateBridge (cratebridge.app): research for Crate

Added 19 Nov 2026 at the user's request: "Add https://cratebridge.app/ as research for 'Crate'". Source: the product's public home page only, read 19 Nov. Nothing was downloaded or installed, and no account was made. Not a covered vendor (no agreement), so this is public-page research, no REA. Items below are what the page says; "not stated" means the page is silent. Nothing here is chosen: the user vets the ideas (IDEAS-REGISTER.md, "Added 19 Nov: CrateBridge").

## What it is
A library sync and management product for working DJs ("one organized library across all apps and devices"). Changes made in a connected DJ app sync to other computers in real time, and sync also runs in the background for changes made outside it. A cloud part ("CrateBridge Cloud") does the syncing. Windows and Mac.

## Features the page shows
- Connects to rekordbox, Serato DJ, Engine DJ, Traktor Pro, djay Pro and VirtualDJ.
- Cleanup tools: Find Duplicates, Fix Metadata, Analyze Key and BPM, Missing Tracks, Relocate Streaming.
- A dashboard of library health: counts of missing files, duplicates, messy tags, and tracks with no key or BPM.
- Smart Scan (named, no detail).
- Import List: a staging area before songs join the library; sources shown are the computer, Beatport, BPM Supreme and Dropbox. Songs in it are "never copied to your DJ software" until added.
- Songlists: forward an emailed song request list (the page's example is a wedding) to a CrateBridge address; it matches the songs to the library and makes a playlist, which is then synced to the DJ apps.
- "Ellie", an assistant that cleans up the library and builds playlists from songlists, and waits for the user's approval before applying changes (chat or a call-me option). Whether it is AI-based is not stated.
- A built-in player with cue points; a track list with title, artist, BPM, key, time and cloud status.
- Audio decoding in the browser (FFmpeg.wasm).

## Not stated
How it reads and writes each DJ app's library; file-format list beyond AIFF, WAV, FLAC, MP3; security and architecture; prices (Lite, Pro and Ultra tiers exist, Ultra includes Ellie, Lite and Pro get a 30-day Ellie trial; an Enterprise plan is linked); its own licence terms.

## What it means for Crate
- It is a competitor for Crate's "one library for every app" job (V2-074, V2-077), but only as a cloud sync layer. Crate's own plan (one record per song, folder or stick hand-over, v3 network sync) goes further on the track record and stays on the user's own machines.
- The standing rules still hold: no song file is ever deleted, moved, renamed or retagged, so any "fix metadata" or two-way write into another DJ app's library is off the table for us unless the user says otherwise (IDEAS-REGISTER IR-004).
- The useful part is the problem list DJs clearly pay to have solved: health checks, duplicates, missing tracks, request lists to playlists, and a staging area before anything touches the library.
