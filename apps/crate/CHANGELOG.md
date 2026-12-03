# Changelog

## 0.0.1 (first runnable window, not released)
- Dark window in the approved design canvas colours; logo placeholder until the user supplies the Crate mark (his own file, unchanged).
- Library: created or opened at `C:\CrateLibrary` (override for test runs: `CRATE_LIBRARY_DIR`); a cloud-synced folder is refused. Built on the shared combine library service.
- Import > Traktor collection (read-only on Traktor's file): streaming reader (one pass, never a panic on a damaged file), dry-run report, one-time drive mapping, backup before the write, import in chunks of 500 (about 120 MB peak at 100,000 songs), playlist tree with folders, lists and smart lists. Cue and grid positions are kept in milliseconds as Traktor wrote them and converted to frames at the first load, at the file's own sample rate.
- Track table: pages of rows from the library (keyset paging), click a header to sort, search box (the library's search grammar), column picker, stars drawn as shapes, one horizontal scroll over header and rows.
- Left tree of the imported playlists: a click shows that list (a folder shows every list under it, a smart list its rule).
- Pre-listen: a play button per row and a bar (play/pause, seek, volume); the output opens only on the first press; silent while a gig is on. The first load tells the library the song's real sample rate and its exact length (the Length column then shows the decoded length; until then it shows Traktor's play time).
- Test helpers: `--screenshot <png>` (draws the window, saves it, closes) and `CRATE_SHOT_IMPORT=<copy of a collection.nml>` (imports a copy before the first frame); `CRATE_DEMO_ROWS=N` shows made-up songs; `CRATE_MEASURE_100K=1` runs the 100,000-song measurement test.

Not in 0.0.1: editing, relink, export, the setup guide, the output-device picker, the gig-prep screens.

Known limits of 0.0.1:
- Pre-listen plays through the Windows default output only (WASAPI shared mode, never exclusive, no ASIO); the output picker comes with Preferences. Not yet tried on a real device (a first-tone test is planned with the user present).
- Length is blank for songs whose file carries no play time (the untitled recordings) until the song is first played; BPM of such songs is blank too.
- A column sort puts empty values first (the library's order decides); in the artist sort the untitled recordings come first.
- Import of 100,000 songs takes about 90 seconds on the Mini PC (indicative; measured on the Yoga later), peak memory about 120 MB.
- Traktor's gain values stay only inside the stored raw entry; cue and grid positions stay flagged unverified until Traktor's calibration export is read.
- The right-hand details panel, editing, relink, export, the setup guide and the gig screens are not built yet.
