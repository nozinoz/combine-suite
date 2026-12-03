# Crate

Private. The library and audio-file tool of the Combine suite, built on the shared parts in the combine repository (`combine_library`, used through a read-only copy named for the commit, `..\combine-api-<hash>`; this repository never edits combine). Plan: crate-stage4-plan.md in the planning repository.

Version 0.0.1: the first runnable window. See CHANGELOG.md for what is in it.

## Rules the code keeps
- Music files are only ever read; no file is moved, renamed or deleted.
- Traktor's own files are only read (the import opens the collection file read-only; tests use copies in `tests/fixtures`).
- The library is created or opened at `C:\CrateLibrary`; a cloud-synced folder is refused.
- A backup comes before every import; an import whose backup failed writes nothing.
- No sound device is opened until a play button is pressed; pre-listen is silent while a gig is on.

## Build and test
Through the build-slot wrapper, with the MinGW environment of Harvesta's `tools\asio-probe\build-asio.ps1` (plain `cargo` fails here with a dlltool error):

    powershell -File C:\HvCapture\tools\with-build-slot.ps1 -Label crate -Run "powershell -File <harvesta>\tools\asio-probe\build-asio.ps1 -AsioSdk C:\SDK\ASIOSDK test --release"

Speed targets (first page under 50 ms, search under 100 ms at 100,000 songs) are measured on the Yoga with the user present; other machines give indicative numbers only (`CRATE_MEASURE_100K=1` runs the 100,000-song import and timing test).

Design: the approved canvas and `crate-window-brief.md` in the planning repository.
