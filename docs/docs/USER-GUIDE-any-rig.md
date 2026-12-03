# Harvesta on any rig (draft)

**Draft for a later build.** These features are on the `hv085-any-rig` branch, not in v0.5 or rc.32. This section joins the main guide when HV-085 is released. Nothing here changes your music or your Traktor files.

Use this when Harvesta goes on a laptop it has never run on, or with a controller, mixer or sound card it doesn't know.

---

## 1. Before you start

- **Install the maker's drivers first.** Harvesta installs no drivers. Your sound card or mixer's driver comes from its maker, the same as for Traktor. Most MIDI controllers need no driver.
- **The gig laptop is offline.** Download the driver on another computer and bring the installer on a USB stick.
- **Bring your rig profile on the same stick,** if you saved one (section 5).

## 2. Set Up This Rig

The guide opens by itself the first time Harvesta starts on a computer. You can open it again at any time from **Help > Set Up This Rig...**, or from **Preferences > Harvesta > This Rig > Set Up This Rig...**. It has seven steps. You can skip any of them.

| Step | What it does |
|---|---|
| 1. Devices | Shows what is plugged in and whether each device's driver is installed. If a driver is missing, it says which one, who makes it and where to get it. **Run an installer...** runs an installer you pick, only when you click. If tracks are missing, it also offers **Find Moved Music...** (section 6). |
| 2. Sound card | Lists every card with its channel count and suggests one: a DJ mixer's card first, then the one with the most outputs. The routing follows the channel count (see below). |
| 3. Buffer | Tests each buffer size the driver allows, smallest first, for 8 seconds each, and keeps the first one with no gap. A driver with a fixed buffer, such as the DB2's, is only checked. It runs only while no deck plays. |
| 4. Mixer | Internal or External mixing, with the suggestion for your card. |
| 5. Controllers | Known controllers set themselves up. An unknown MIDI controller gets the guided set-up (section 3). |
| 6. Check | The pre-gig check, for this rig (section 7). |
| 7. Rig profile | Saves this rig under a name (section 5). |

**How the outputs are routed**

| Sound card | Routing |
|---|---|
| 2 channels (for example the laptop's own sound) | Master only. A note explains how to get a headphone cue. |
| 4 or more channels | Master on 1/2, headphone cue on 3/4. |
| A DJ mixer such as the Xone:DB2 | External mixing, one deck per channel pair. |

## 3. A controller Harvesta doesn't know

The guided set-up asks you to use each control in turn: "Press PLAY on the left deck", "Move the left deck's volume fader", and so on.

- **26 steps cover the two-deck basics.** Each has **Skip** and **Undo**.
- **A control can't be used twice.** If you press one that's already assigned, it's refused with a warning.
- **SHIFT.** After the basics, it asks for your SHIFT button, then sets up SHIFT + Key Lock, SHIFT + tempo master and SHIFT + previous cue for each deck. If the controller has no SHIFT button, Skip at that step ends the set-up.
- **Lights.** If the controller can take MIDI back, its lights are set up too.

The result is a normal Generic MIDI mapping. You can change it afterwards in the Controller Manager like any other.

## 4. The Controller Manager

**File > Preferences... > Controller Manager** works as Traktor's does: Add..., Import, Export, Learn, Duplicate, Delete and the Assignment Table. **Edit... > Export as Traktor .tsi...** saves a MIDI mapping in Traktor's format. Controls Traktor has no command for, such as stems, are left out, and the status line names them. Keyboard mappings export only in Harvesta's own format.

- **Add...** also has **Guided Set-up...** and **Kontrol X1 MK1 (built in)**.
- **A live picture of the controller** sits above the Assignment Table. Its controls are in three columns: left deck, global and right deck. A control lights while you use it on the device. Click it to jump to its row.
- **Clash warning.** If one control drives two rows under the same conditions, the Assignment Table warns you.

## 5. Rig profiles

A rig profile holds a rig's sound card, routing, mixing mode and all its mappings, under a name you choose.

- **Save** one at the end of the guide, then **use**, **export**, **import** or **delete** it from the same place.
- **Export** it to a USB stick, then **import** it on another computer to get the same set-up.
- **Plug in gear that matches a saved rig** and Harvesta offers to switch to it. It never switches by itself, and never while a deck plays.

## 6. Music on a new drive

If your music is on another drive or in another folder, the tracks show as missing.

1. Open **Track Collection > Find Moved Music...**. The guide also offers it in step 1.
2. Pick the folder or drive.
3. Harvesta finds each track by its file name, then checks its length is within 1.5 seconds.

- A file with the same name but another length counts as another version. It's left alone and listed.
- If several files fit, you choose with **Relocate**.
- It only reads your music. Nothing is moved, renamed, changed or deleted.

## 7. The pre-gig check on another rig

With a rig profile in use, the check follows that rig:
- its sound card and buffer;
- each MIDI controller its mappings use;
- the X1s only if the rig has them.

With your gig rig, or no profile in use, the check is exactly as before.

## 8. Not done yet

- **Not yet tried on real hardware:** the buffer test, and the guided set-up on a real controller.
- **The cold-rig test:** from the installer to a two-deck mix in 15 minutes, then an hour with no gaps.
- **Few known devices so far:** the Xone:DB2, the Kontrol X1 MK1 and the Mixtrack Pro FX, which is recognised by name only.
