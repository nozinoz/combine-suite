# HV-190 Photon bench harness (prepared 23 Nov 2026; NOT run)

Black box only: Photon's own app, speed and quality, no extraction of .model4 weights, no installs or setting changes on the Yoga, test clips only (MUSDB18-HQ test set; no songs of the user's). Photon 2027.0.12 is installed on both the mini PC and the Yoga (path `C:\Program Files\BorisFX\iZotope\Photon\iZotope Photon 2027.exe`, read-only look). Whether the app has a batch/command-line mode is not known; the plan below needs only its normal "separate, then export stems" use.

## Inputs (already made on the mini PC, 575 MB)
`C:\HvCapture\stems-diag\photon-bench\in\`: q00..q09 (30 s clips, 16-bit WAV, first 30-60 s of every 5th MUSDB test track) and 3 speed songs: speed_2m30 (141.7 s, Hollow Ground - Ill Fate), speed_3m15 (198.9 s, Moosmusic - Big Dummy Shake), speed_6m15 (375 s, two test tracks joined). Reference stems for the quality clips are in `photon-bench\ref\` (404 MB). Copy ONLY `in\` (171 MB) to the Yoga, to `C:\HvTest\photon-bench\in` (not the user's music folders). Scripts: `ozone-bench\photon_prep.py`, `photon_score.py` in this folder.

## Why 10 x 30 s and not the 50 full tracks
Photon's speed is unknown (estimate 2-3 min per minute for the HQ model). 50 full tracks = 3.5 h of audio, far past the 60-min stems cap. 10 x 30 s = 5 min of audio (about 10-15 min of Photon time per model); the three speed songs = 12 min of audio (about 25-35 min per model if the estimate holds). Run order and cut-off: quality clips first, then the speed songs shortest first; stop at 60 min total, report what finished.

## Driving the GUI as a black box (per model, in order: "Music - 4 Stems Ultra" (music4hq), then "Music - 4 Stems")
1. Quit other apps; Yoga on mains, DJ power mode as for the other stems tests; note battery/thermal state.
2. Open Photon, load one input file, choose the model, run the 4-stem separation, export the four stems (drums, bass, vocals, other) as WAV 24-bit or float into `C:\HvTest\photon-bench\out\<model>\<clip>\` named `drums.wav bass.wav other.wav vocals.wav` (rename if the app names them differently; no other change to the files).
3. Time: a watcher script (read-only PowerShell, no setting changes) logs the clock at three points per clip: the operator's start (stamped by pressing Enter in the script just before clicking Separate), the first and the last stem file appearing in the output folder; speed = (last file time - start) / song length, reported in seconds per minute of song. Also record the Photon app's own progress readout if shown, and peak working-set memory of the Photon process (Get-Process, sampled every 5 s) .
4. Do the three speed songs with no other app busy; then, if wanted, one repeat of speed_3m15 while a Stem Deck plays in Harvesta for callback cost (median/99th/worst from Harvesta's callback_cost event). Do not start this if a guard or foreign input shows up.

## Quality
Copy `out\` back to the mini PC (`C:\HvCapture\stems-diag\photon-bench\out\`; size: 10 clips x 4 stems x 30 s x 24-bit ~ 0.3 GB per model; speed songs are not scored, so they need not be copied). Then on the mini PC: `stems-venv\Scripts\python.exe -I scripts\photon_score.py <model>` (museval, 1 s windows, per-track nan-median, plus whole-clip, same as the Ozone/HT-Demucs scoring). For the comparison on the same clips, HT-Demucs standard and Ozone-small need their own runs on these 30 s windows (mini PC, not the Yoga): `harvesta_pro --separate` for HT-Demucs; `ozone_run.py` pattern for Ozone; score each with `photon_score.py`.

## Yoga needs
Disk: in 0.17 GB + out about 0.6 GB for both models (speed outputs about 1.5 GB if kept; delete them after timing) = under 3 GB of the roughly 18 GB free. Run length: at most 60 min inside the Yoga window. No exe has to be built; Harvesta-test needs Photon only. Cleanup after: delete `C:\HvTest\photon-bench` (data copies, free to delete), quit Photon, leave the app installed.

## Steps for Harvesta-test
1. Check the Yoga is idle and nobody is using it; stop if a guard or foreign input shows up.
2. Copy `photon-bench\in` to `C:\HvTest\photon-bench\in`.
3. Per model, the steps in "Driving the GUI"; keep a text log with the start/first/last times per clip.
4. Copy `out\` and the logs back to the mini PC; message DEV4 (score, write the numbers to the planning note).
5. Delete the Yoga copy; report "Yoga free".
Not to do: no `.model4` file is opened, copied or read; no weights, no extraction; no settings or installs.
