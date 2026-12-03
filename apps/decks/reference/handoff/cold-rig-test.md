# Cold-rig test (HV-085), on the X1 Yoga with rc.37

**Goal:** you take Harvesta from a clean start to a two-deck mix with a working headphone cue in **15 minutes or less**, without help from Dev. Then it plays for **1 hour with no gaps**.

**Where:** the X1 Yoga. All testing now happens there; the Carbon is a backup.

**Time needed:** about 1 hour 30 minutes of your time:
- 15 minutes of set-up;
- 1 hour of playing, which you only start and check;
- a few minutes for notes.

You use only gear you already have.

**Before you start** (Dev does the first two; the rest are your steps):
- Dev installs rc.37 on the Yoga, as `C:\HvTest\Harvesta-PRO-Setup-v0.5.0-rc.37.exe`. This is a test build; nothing is published.
- Dev **moves the Yoga's Harvesta data folder aside**, to `C:\HvTest\data-before-coldrig`. Harvesta then starts as if it had never run there.
  - Your music in `C:\Users\nozzi\Music` stays untouched.
  - Your old set-up comes back afterwards: Dev puts that folder back if you want.
- **Plug the charger in.**
- **Pause Windows Update for the test:** Settings > Windows Update > Pause. Windows restarted the Yoga on its own at 17:06 on 12 Nov.
- **Plug the DB2 and the X1s straight into the Yoga, not through the monitor hub or dock.** The hub didn't pass the DB2 through.
- Close Traktor and anything else that uses the DB2 or the X1s.
- DJ power mode is in rc.37, but every option is off until you decide on each one. Leave it off for this test, so the result is Harvesta itself.

**Start a timer when you open the installer.** Note the time at each step.

## Run 1: the Yoga's built-in sound, one X1

| # | Step | Good looks like | Time | Note |
|---|---|---|---|---|
| 1 | Run `Harvesta-PRO-Setup-v0.5.0-rc.37.exe`. Approve the Windows prompt, then start Harvesta | The System check lists the Yoga's sound devices and controllers as information only. Nothing warns about a DB2 or X1. Harvesta opens "Set Up This Rig" by itself | | |
| 2 | Devices | It lists the Yoga's sound. Plug in one X1: it shows up | | |
| 3 | Sound card | It suggests the built-in sound: 2 channels, master only, with a note about cue | | |
| 4 | Buffer | The test runs and picks a size. You hear no click when it's done | | |
| 5 | Mixer | Internal is suggested | | |
| 6 | Controller | The X1 works for loading, play/cue, sync and FX from its built-in mapping | | |
| 7 | Check | Help > Pre-gig Check shows this rig, with nothing to fix or a plain fix. It also has a "DJ power mode: off" line | | |
| 8 | Save | Save the rig as "Yoga built-in" | | |
| 9 | Mix | Add your music folder if it wasn't found. Load 2 tracks, play both and blend with the X1. Cue is on master only, as the note said | | |
| 10 | Clock stops | Was it 15 minutes or less? | | |
| 11 | 1 hour | Leave both decks playing or looping for 1 hour. Dev reads the gap count from the Yoga's health log | | |

## Run 2: the DB2 and both X1s (your gig rig, on this laptop)

| # | Step | Good looks like | Time | Note |
|---|---|---|---|---|
| 12 | Plug the DB2 straight into the Yoga, and the second X1 | Devices shows the DB2 and both X1s. If the DB2 isn't on USB, the message says to plug it straight into the laptop, not through a hub or dock | | |
| 13 | Sound card and mixer | DB2 on ASIO, External, one deck per pair (A 1/2, C 3/4, B 5/6, D 7/8) | | |
| 14 | Check | The pre-gig check passes for the DB2 rig: driver, stream and both X1s | | |
| 15 | Rig profiles | Save it as "Yoga DB2". Switch between "Yoga built-in" and "Yoga DB2", with the decks stopped. Each brings its own sound card back | | |
| 16 | Export/import | Export "Yoga DB2" to a USB stick, delete it, then import it. It comes back the same | | |
| 17 | Close | Close Harvesta normally, then start it again. No "closed unexpectedly" notice | | |

## Run 3: later, when it's here

| # | Step | Good looks like |
|---|---|---|
| 18 | Your brother's Mixtrack Pro FX | Recognised by name. The guided set-up maps it. Its built-in sound card plays master and cue (HV-083) |

## What to tell Reqs

- The time for each step, and the total.
- Anything you had to look for, or couldn't find.
- Anything that sounded wrong.
- Whether you'd trust it on a borrowed laptop at a gig.
- Whether to put your old Harvesta set-up back afterwards (`C:\HvTest\data-before-coldrig`).
