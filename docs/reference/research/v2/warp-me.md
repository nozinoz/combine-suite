# Warp Me (Lessons In Live): research for beat grids on audio with a moving tempo

Added 19 Nov 2026 at the user's request ("add [the Warp Me page] as research for beatgrid mapping for audio with moving tempo"). The link the user sent was an Instagram ad; it was opened without its tracking parameters (lessonsinlive.com/register/warp-me/). Source: that public product page only. Nothing was downloaded or bought, and no form was filled in. Not a covered vendor, so no REA. "Not stated" means the page is silent. Nothing here is chosen: the user vets the ideas (IDEAS-REGISTER.md, "Added 19 Nov: Warp Me").

## What it is
A desktop app (Warp Me 1.5.0, Mac and Windows) that warps audio for Ableton Live: it works out where the beats really are in a recording and writes that map out as warp markers. Aimed at older and live-played material (disco, funk, soul, live bands) where the tempo wanders. WAV, AIFF, FLAC and MP3, up to 30 minutes a file. 30-day trial; 16 euros on sale (49 euros list).

## The method it shows
- A neural beat tracker finds the beats and puts the "1" on a bar line. The page does not name the model.
- One warp marker per beat by default; it can be per bar or every 8 bars instead.
- It checks the grid bar by bar and flags uncertain stretches with CHECK and NEXT buttons, so the user listens only where it doubts itself.
- The user can shift the downbeat one beat at a time with arrow buttons.
- A metronome plays on the new grid before anything is sent on.
- An ORIGINAL view shows how far a single fixed tempo would drift from the real beats.
- Markers stay editable in Ableton Live; free-tempo playing and tracks with no clear beat may still need manual work (the page says so).

## Not stated
Which beat model; how doubtful bars are scored; how it handles a drummer who speeds up and settles; accuracy figures.

## What it means for us
It is the same job as HV-123 (Follow tempo, held by the user on 19 Nov for a later 1.x), HV-169 (first downbeat) and specs/dynamic-grid-1.2.md: an outside beat tracker as the reference, a per-beat grid, and a human check only where the machine is unsure. Its ORIGINAL view is a way to show the DJ why a drifting song needs a moving grid. Our own outside reference candidate is Beat This! (already approved for HV-123 on copies); this page gives the product shape around such a tracker, not its algorithm.
