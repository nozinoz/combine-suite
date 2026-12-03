# HV-126 notes: recording tracklists in other DJ tools (low priority)

This is for DEV1's HV-126, a recording tracklist. Desk findings come first; the Carbon window adds Traktor and rekordbox only if time allows, after HV-168, HV-166, HV-169 and HV-129.

## Mixxx 2.5 (source, read only; facts, no code)

| Question | Finding | Where |
|---|---|---|
| Does it write a tracklist? | Yes. A **.cue file** next to each recording, **on by default** (`[Recording] CueEnabled`). An extra per-track FILE line (the source song's path) is off by default. | dlgprefrecord.cpp; enginerecord.cpp (openCueFile, writeCueLine) |
| Format | Header: PERFORMER and TITLE (the recording's Author and Title preferences, only if set), then FILE with the recording's name and no path; the type is MP3 or AIFF when it is one, otherwise WAVE. Then per track: `TRACK nn AUDIO`, `TITLE`, `PERFORMER`, an optional `FILE` (the source path), and `INDEX 01 mm:ss:ff`. Titles and artists come from the library tags. There is no album and no BPM, and quotes in names are not escaped. | enginerecord.cpp |
| When a track starts | The time the deck becomes the **loudest audible deck**. A deck counts only if it is playing, its pre-gain is above 0.25 and its fader is not at 0; its loudness is the fader times the crossfader gain. The check runs **every 2000 ms** (PlayerInfo), plus a 16-callback debounce, so an entry can be **up to about 2 s late**. Mixxx's own source calls the timing "woefully inaccurate". The frames are 1/75 s, but only as precise as the 2 s check. | playerinfo.cpp (lines 14, 77), enginerecord.cpp (line 15) |
| Naming and place | The Directory preference, by default `Music/Mixxx/Recordings`. Files are named `yyyy-MM-dd_hh'h'mm'm'ss's'`, with the .cue beside the audio. | recordingmanager.cpp |
| Split files | By default at 4 GB. The options are 650 MB to 4 GB, 60, 74, 80 or 120 minutes, or none; none is not offered for WAV and AIFF. Parts are named `<base>part2` and so on, and each gets its own CUE starting again at TRACK 01. | recordingmanager.cpp |
| Other lists | There is no text tracklist in the recording code. Besides the CUE, a tracklist can go in the file's comment tag (`tracklist_as_comment`), and the library's History playlist also lists the songs played (grepped only, medium confidence). | — |

The Mixxx files read are listed in `reference/parity/rea/ledger-rows-hv168.md` under HV-126.

## Traktor 4.4.1 and rekordbox 7.2: not observed yet

These are for the Carbon window if time allows:
- Traktor's Audio Recorder: its file naming, and whether it writes a cue file or tracklist, and where.
- rekordbox's recording and auto-record: whether it writes a .cue or tracklist, what is in it, and when its markers start.
