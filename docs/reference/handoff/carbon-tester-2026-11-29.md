# Carbon tester handoff, 2026-11-29

Written at Strategy's request before this chat is archived. Not committed or pushed (Strategy commits).

## Carbon state (last checked 26 Nov)

- Carbon is at 192.168.0.121 (ssh alias `carbon-nos`). Shut down normally at 23:32 on 25 Nov; powered on again 26 Nov (booted 08:15). Still on at the 26 Nov rekordbox close check. Not checked since. Do not assume state; verify over one ssh session before relying on it.
- rekordbox 7.2.20 is installed (`C:\Program Files\rekordbox\rekordbox 7.2.20`). Strategy says it stays closed from now on.
- rekordbox window of 26 Nov is closed and accepted. Nothing was restored or deleted. Snapshots are in `C:\HvTest\rekordbox-window\pioneer-before` (master.db, rekordbox3.settings, USBANLZ). The settings file is deliberately not copied anywhere because it holds login tokens.
- Earlier Lenovo work (25 Nov): Lenovo services disabled, Store app removed, Adobe/Teams/Fanatec/Perplexity removals done. Restore script: `C:\HvTest\prep\restore-carbon-lenovo2.ps1`.
- KeepAwake: stopped. Nothing of ours left running as far as last checked. Check `powercfg /requests` before any new job.
- Open item on the Carbon: an unrelated permanent WMI event filter in root\subscription was seen on 25 Nov and not inspected.

## Outstanding

- Traktor calibration session with the user (10 min, Traktor calibration export, from `crate-sessions-with-user`). Raised for the 1.1 publish day. I do not have a record of what was prepared for it, so confirm the scope with Strategy before doing anything.
- Full USB export from the rekordbox window was never made: no `export.pdb` or `exportExt.pdb` exists on the Carbon. Only `Untitled Playlist.m3u8` was produced. Crate would need that export if it is wanted.
- The batch 2 plan (`C:\HvCapture\gen\lean\carbon-batch2-plan.csv`) is reported, but Phone Link is the only item proposed, and the WWAN/SIM state was never read.
- The full inventory and the Lenovo uninstall plan CSVs (job 1) were never produced. Strategy was asked and has not answered.

## Results not yet reported

- None known. Everything from 25 and 26 Nov was reported to Strategy.

## Standing rules

- Never touch music files: never delete, move or rename a song, and nothing under Music folders (including `Music\_Serato_`). Adding and editing on the Carbon is allowed only where a brief names it.
- No restarts of any machine without Strategy's word. Normal shutdown only at the end of a night when Strategy says so.
- Never touch Traktor, rekordbox, Serato or Mixxx or their data unless a brief names it. Competitor apps only in a named window, test folder only.
- ONE ssh session per job, no polling loops, nothing left running.
- Never connect to or touch the Yoga. Harvesta-test owns it.
- Never remove Defender, firewall, Windows Update, drivers, audio, USB, networking, OpenSSH, Citrix, deviceTRUST, Office, DJ software or the Lenovo keep-list.
- Ask the mini PC Mini PC tester before any dry run on the mini PC.
- Write manifests as UTF-8. Report honestly, including what was not verified.

## First three things the successor must do

1. Read this file, then ask Strategy (`local_d6ac0033-7f69-460a-9687-04334e7fdd45`) for the current order before any ssh to the Carbon.
2. Once authorised, do one read-only check of the Carbon: `powercfg /requests`, uptime, disk, and whether any rekordbox or DJ process runs. Report before doing anything else.
3. Ask Strategy whether the Traktor calibration session and the full USB export are still wanted, and what was prepared for the Traktor session, before starting either.
