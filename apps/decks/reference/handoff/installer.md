# Installer: handover from Harvesta-Reqs to Harvesta-dev (2026-11-05)

Branch `installer` (worktree `C:\Claude\ArtCraft\Harvesta-installer`), on top of d525925 (v0.3
updater). Build target used: `C:\Claude\ArtCraft\target-updater` (WinLibs MinGW first on PATH).

## Requirements (from the user)

1. A modern install wizard, Harvesta-branded (user chose this over Inno Setup).
2. The wizard calls out dependencies based on the hardware and what Harvesta needs to run.
3. Installs to `C:\Program Files\Harvesta`.
4. Updates without permission prompts (user chose this over one UAC prompt per update): setup
   gives the installing user Modify rights on the install folder, so update.rs's swap keeps working.

## Design as built

- One exe. `harvesta_pro.exe` acts as setup when its file name contains "setup" (release asset
  `Harvesta-PRO-Setup-vX.Y.exe`, same bytes) or with `--setup`; `--uninstall` opens the uninstall
  window (Settings > Apps runs it); `--elevated-install <dir> <sid> <result file>` is setup's
  administrator half. Dispatch at the top of `main()`.
- `app/src/install.rs`: wizard runs as the user; Install runs the admin half via ShellExecuteEx
  "runas" (one UAC prompt): create folder, `icacls /grant *<user SID>:(OI)(CI)M`, copy the exe
  (an existing one is moved aside with `update::swap`, now `pub`). Then as the user: shortcuts
  (PowerShell WScript.Shell, Start menu / Desktop), Settings > Apps entry under **HKCU**
  `...\Uninstall\HarvestaPRO` (so the app can correct DisplayVersion after a self-update:
  `install::refresh_registration()` runs at each start). Uninstall: shortcuts, HKCU key,
  `%LOCALAPPDATA%\Harvesta`, optionally `%APPDATA%\Harvesta` (and the old data folder, if it is empty); the exe and folder are deleted by a
  detached `cmd` after the window closes (only harvesta_pro.exe / .old.exe, then `rmdir` if empty).
- `app/src/syscheck.rs`: Windows build, memory, disk space (Block under 100 MB; Warn under 2 GB =
  3-hour recording), screen size vs 1100 × 700 logical, graphics adapter (from wgpu), sound outputs,
  **Xone:DB2** (USB vendor 22F0 or a WASAPI name with Xone/DB2; ASIO driver = a key under
  HKLM\SOFTWARE\ASIO with Xone/DB2, e.g. "Xone:DB2 USB ASIO driver"; link to A&H page, **URL not
  verified**: allen-heath.com returned 403 to the fetch), **Kontrol X1 MK1** count (info only: no
  controller support yet), GitHub reachable for updates.
- `app/src/setup.rs`: the wizard (Welcome, System check, Options, Installing, Done) and the
  uninstall window. `HARVESTA_SETUP_SHOT=<page 0-4>:<file.png>` saves a picture of a page and closes.
- `app/src/sys.rs`: `usb_instance_ids()` and `count_usb_vendor()` split out of `usb_device_count`.
- Cargo.toml: more windows-sys features (Registry, Security, Shell, Threading, FileSystem,
  SystemInformation).

## State

- `cargo test --release`: 214 passed (new: registry round trip, SID check, path compare, DB2
  check logic, all checks run on this PC, USB vendor count).
- Release build OK. Screenshots of all 5 pages look right (System check on this PC: all green).
- **Not done / not tested:**
  - A real install (needs the UAC click), upgrade over an installed copy, uninstall from
    Settings > Apps, and a self-update of an installed copy in Program Files.
  - Cosmetic: "1537 GB free on C:." (double full stop: drive text ends in ':'); the step marks
    (✔ ▶) render as coloured emoji.
  - `tools/release.ps1`: also upload the exe as `Harvesta-PRO-Setup-vX.Y.exe`; README of
    nozinoz/harvesta-releases: "download the Setup and run it"; CHANGELOG v0.3 entry for setup.
  - Nothing committed on this branch yet.
