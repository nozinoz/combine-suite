# devhandles

Counts, per process, the open handles to a device's kernel objects. Built for HV-034: after many
DB2 reopens, does Harvesta still hold the same number of handles on the DB2's device, or does each
reopen leak one?

Std only, raw ntdll/kernel32 calls, standalone crate (not in the app/ workspace). Read-only: it
duplicates handles into itself just long enough to read their names and never changes anything in
other processes.

## Build

    cd tools/devhandles
    cargo build --release          # tools/devhandles/target/release/devhandles.exe
    cargo test --release           # parsing and matching tests, no Windows needed

(In Git Bash put the WinLibs mingw64\bin first on PATH if dlltool fails, as for app/.)

## Run (elevated prompt)

Open **PowerShell or Command Prompt as administrator**. Without elevation most other processes
cannot be opened (access denied) and their handles are not counted; the tool says so on stderr.
Even elevated, a few protected processes are skipped; that is reported and harmless.

    devhandles --match <text> [--match <text> ...] [--pid <n>] [--name <exe>]
               [--every <ms>] [--csv] [--names] [--all]

| Option | Meaning |
|---|---|
| `--match <text>` | Count File-type handles whose kernel object name contains the text (case-insensitive). Repeatable; each text gets its own count, and `hits` is the number of handles matching at least one. |
| `--pid <n>` / `--name <exe>` | Only that process (name is the exe file name, e.g. `harvesta.exe`). With either, the process is listed even when it has no match. |
| `--every <ms>` | Repeat every N ms until Ctrl+C. |
| `--csv` | One CSV line per process per sample: `time_ms,pid,process,total,match:<text>...,hits`. |
| `--names` | Also print the full object name of each matching handle (use this first to find out what the DB2's names look like). |
| `--all` | List every process, not just those with hits. |

Output without `--csv`:

    [0.6 s] 1054068 handles in the system
    harvesta.exe (pid 4242): total 311, XONE=2, CONTROL=1

`total` is every handle the process holds, of all types, so a growing `total` with flat match
counts points at a different leak than the device.

How it works: `NtQuerySystemInformation(SystemExtendedHandleInformation = 64)` lists all handles;
File-type handles (type index learned at start from the tool's own `NUL` handle) are duplicated
into the tool with `PROCESS_DUP_HANDLE` and named with `NtQueryObject(ObjectNameInformation)` on a
worker thread with a 100 ms timeout (a few pipe handles block; they are abandoned and counted as
"timed out"). Handles with access mask 0x0012019F, 0x001A019F or 0x00120189 are not queried at all.

## HV-034: handle count before, during and after 200 DB2 reopens

Goal: the counts after the reopens end where they started, with exactly one `\CONTROL` handle and
one file-object handle on the DB2 per Harvesta process.

1. With the DB2 plugged in and Harvesta **not** running, find the device's name pattern once:
   start Harvesta, then in the elevated prompt

       devhandles --name harvesta.exe --match XONE --names

   Look at the printed names: the DB2 control endpoint ends in `\CONTROL` and the stream/file
   object is the other name under the same device. Adjust `--match` if the device path does not
   contain `XONE` (any distinctive part of the path works, for example the VID/PID text).
2. **Before:** with Harvesta running and the DB2 open and idle, record the baseline:

       devhandles --name harvesta.exe --match XONE --match CONTROL

   Expect `XONE=2, CONTROL=1` (one control handle and one file object). Note `total` as well.
3. **During:** start the logger in a second elevated window and leave it running while you do the
   200 reopens (the app's reopen loop, or unplug/replug if that is the test):

       devhandles --name harvesta.exe --match XONE --match CONTROL --every 1000 --csv > reopen-handles.csv

   In a healthy run `XONE` and `CONTROL` never rise above the baseline by more than the one
   transient pair while a reopen is in flight, and fall back each time.
4. **After:** stop the logger (Ctrl+C), let the app sit idle for ~10 s, and take the same reading
   as step 2. **Pass:** `XONE`, `CONTROL` (and `total`) equal the baseline, again one `\CONTROL`
   and one file object. **Fail:** the counts rose by about 1 per reopen (200 more), the
   signature of a leaked handle per reopen.

Also run it with no `--name` (`devhandles --match XONE --match CONTROL`) once: any other process
listed (Traktor, a stale Harvesta, a driver helper) is holding the device too.
