# Traktor Pro 4.4.1: cue, load marker, AutoGrid, sync start (HV-166 / HV-168) - REA, mostly NOT reached

Binary: `C:\Program Files\Native Instruments\Traktor Pro 4\Traktor Pro 4.exe`, sha256 starts 004adb3f (verified: 004adb3f0cc5112f...7333). Image base 0x140000000. Date 2026-11-17. Covered by the NI blanket agreement. Traktor was not run; static and read-only.

Method: the `rea` MCP server has no analysis provider here (no GHIDRA_INSTALL_DIR), so Ghidra 12.1.4 headless was run on the saved project `ghidra-cache\004adb3f0cc5112f-f2dfab6faedc84f0` (read-only, no re-analysis) with a small search/decompile script. Each run reloads the 570 MB program and takes 15 to 25 minutes, which limited how far the trace went.

## Result in one line

I found where the settings behind these questions are stored and read (all are preference plumbing). I did NOT reach the code that acts on them (load cue, quantize, phase correction, AutoGrid). Every behavioural answer below is therefore "unknown". Nothing is guessed.

## What was found (high confidence, but settings only)

Preference keys, their registration and storage:
- `Loading.Advanced.CueToMarker` (string 0x14316fde8) and `Transport.Synchronize.Start` (0x14316fe68): read in the loader FUN_1405367f0 (0x1405367f0). Both are plain booleans copied into a byte array of the settings struct: CueToMarker = byte 6, Synchronize.Start = byte 8. Registered in the big preference table FUN_140c04fe0 (0x140c04fe0). Called from FUN_140514590.
- The same setting is also built as a view-model preference object in `traktor::viewmodel::LoadingSettings` (constructor FUN_140c652a0, 0x140c652a0; sibling keys Loading.Security.NoLoading, StopDeck, DuplicateWhenLoading, Loading.Advanced.AutoLoad, Transport.Synchronize.FadeMarker). It is created only if a feature flag byte in its parameter block is set (the same block gates the Synchronize.FadeMarker object).
- `Transport.Loops.PhaseSyncOnExit`: read in FUN_140514590 (0x140514590, 12 KB, the main settings loader); boolean stored at offset 0xaa4 of the settings struct.
- `Transport.SyncMode`, `Transport.MasterQualified`, `Transport.OnAirDecksMaster`: `traktor::viewmodel::SyncModeSettings` (constructor FUN_140c68640, 0x140c68640).
- `AVTransportLoadMarker`, `AVCupMode`, `AVSyncMode`: only RTTI type names of preference-dialog pages (`PreferenceDialogPage`) at 0x161c51c62, 0x161c2d98a. They are UI pages, not logic. `onTrackAutoGrid` exists as `TraktorApp::onTrackAutoGrid(int, ControlValue const&)` (a handler with a lambda, RTTI at 0x161b16023 and 0x161ba325a); its code was not reached (no direct string xref, it is found only through its type info).
- These facts only confirm that the settings exist as three independent booleans (CueToMarker, Synchronize.Start, PhaseSyncOnExit) plus a SyncMode setting. They say nothing about what the engine does with them.

## Per question

### B1. Load cue on, no Load Marker: where does the playhead go?
Unknown (not reached). Confidence: n/a. Only the setting storage is known (byte 6 above).

### B2. Silent-intro skip on load?
Unknown (not reached).

### B3. Pickup 1/4, 1/2, 3/4 beat before the downbeat: first sound or beat 1? Nearest-beat rule or threshold?
Unknown (not reached).

### B4. Same with the preference off, and with SNAP off?
Unknown (not reached).

### B5. How AutoGrid picks the first beat/downbeat (phrase markers 16/32 back-calculated?)
Unknown. The handler is `TraktorApp::onTrackAutoGrid`; the analysis that sets the grid lives in the analysis engine, which was not traced. The user's hypothesis (phrase markers found across the song, then back-calculated) is neither confirmed nor refuted here.

### A1. Stab on a stopped deck in BeatSync with master playing (CUE, hotcue, CUP Instant / On Release); effect of Quantize and TempoSync
Unknown (not reached). `Transport.SyncMode`, `MasterQualified`, `OnAirDecksMaster` exist as separate settings (above).

### A2. If it pulls in: nudge, stretch or skip? Cap and convergence time? Key Lock?
Unknown (not reached).

### A3. What does Transport.Synchronize.Start control?
Partly. It is a boolean preference, stored in the same settings struct as CueToMarker (byte 8), registered in FUN_140c04fe0. Its consumer was not located, so what it controls (for example sync-on-start versus sync-on-load) is unknown.

### L1 / L2 / L3. Stab with an active loop; cue inside a loop; master deck looping and PhaseSyncOnExit
Unknown for L1 and L2. For L3 only: PhaseSyncOnExit is a plain boolean (offset 0xaa4 in the settings struct read by FUN_140514590). What it does, and whether phase is measured against loop length, is unknown.

## Open / needs observation

Everything behavioural. Two ways forward:
1. Static, continued: find the consumers by locating readers of the settings-struct bytes (byte 6 and 8 of the FUN_1405367f0 array, offset 0xaa4 of the FUN_140514590 struct) through the six callers of FUN_140514590 (FUN_140537070, FUN_14051f410, FUN_1405236f0, FUN_140538ee0 and two vtable slots), then follow into the deck/transport classes (CueControl, QuantizedActionWrapper, AVHasPhaseSync by RTTI). Needs an indexed provider (working `rea` server with GHIDRA_INSTALL_DIR, or a pre-built xref index) because each headless run costs 15 to 25 minutes.
2. Live observation on the test laptop (recording of playhead after load with pickup tracks at 1/4, 1/2, 3/4 beat, SNAP on/off, preference on/off; CUE/hotcue/CUP stabs in BeatSync with a looping and a non-looping master). B1 to B4 and A1/A2/L1 to L3 are quick to settle this way.
