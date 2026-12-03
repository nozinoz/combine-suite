# X1 capture session: step by step

**Goal.** Harvesta will talk to your two Kontrol X1 MK1 units the way Traktor does: through Native Instruments' own X1 driver, which stays installed, so Traktor and Harvesta both keep working with no driver swaps (decided 5 Nov 2026). For that, Claude needs two recordings of Traktor while you use the X1s:

1. **The USB recording** (Parts 1 to 5, USBPcap and Wireshark): what goes over the cable. It shows which bit or word belongs to which button, knob or encoder, and how the lights are driven.
2. **The driver-call recording** (Part 6, API Monitor, with USBPcap still running): what Traktor says to NI's driver (the `DeviceIoControl` calls with codes starting 0x8089). It shows how to ask NI's driver for the same thing.

**Time.** About 35 minutes for the session itself: the USB recording (two units, about 6 minutes each) and the driver-call recording (about 8 minutes). Part 0 is a one-off set-up of about 20 minutes plus a restart. Do Part 0 beforehand if you can, because USBPcap needs a restart.

**You need.** The laptop (Carbon-Nos), both X1s plugged in the way you normally use them, Traktor Pro **3.11.1** (not Traktor Pro 4), and internet for Part 0.

**Golden rules**

0. Do not change the X1s' driver (no Zadig, no "Update driver" in Device Manager). Both units stay on NI's driver.
1. Never press SHIFT and HOTCUE together. That switches the unit to MIDI mode and spoils the recording.
2. Do not unplug or replug anything once the capture is running.
3. Do not load a track in Traktor until the bonus step at the end.
4. If you slip in a group (wrong button, double press, lost count), do not stop. Wait 5 seconds hands off, then do that **whole group again from its first step**. Claude's decoder uses the last complete try.
5. The 5 second hands-off gaps are the markers the decoder uses. Do not skip them, and do not pause for more than about 3 seconds inside a group.

---

## Part 0. One-off preparation (about 15 minutes)

Everything in this part is typed in an **administrator PowerShell**: right-click the Start button, choose "Terminal (Admin)" or "Windows PowerShell (Admin)", answer Yes.

### 0.1 Make a restore point (about 1 minute)

USBPcap installs a small Windows driver that sits between Windows and the USB hubs. It is widely used and normally harmless, but a restore point makes it easy to undo.

```
Checkpoint-Computer -Description "Before USBPcap and Wireshark" -RestorePointType MODIFY_SETTINGS
```

- If it says System Protection is off, run `Enable-ComputerRestore -Drive "C:\"` and then repeat the command above.
- If it warns that a restore point was already made in the last 24 hours, that is fine: the earlier one counts.
- To go back later (only if something misbehaves): Start menu, type "Create a restore point", then System Restore.

### 0.2 Install Wireshark, then USBPcap (about 5 minutes)

Install them **in this order**, because the USBPcap installer plugs itself into Wireshark if Wireshark is already there.

These are the official winget package IDs, checked on the laptop on 4 Nov 2026 with `winget show` (Wireshark 4.6.9 from the Wireshark Foundation; USBPcap 1.5.4.0 from desowin):

```
winget install --id WiresharkFoundation.Wireshark --source winget --exact --accept-source-agreements --accept-package-agreements
winget install --id desowin.USBPcap --source winget --exact --accept-source-agreements --accept-package-agreements
```

If you prefer to download by hand: wireshark.org and desowin.org/usbpcap are the official sites.

### 0.3 Restart (about 3 minutes)

USBPcap is a kernel filter driver. It only attaches to the USB hubs when they start up, so **restart Windows** now. (If you cannot restart, unplug both X1s, wait 5 seconds and plug them back in, but a restart is more reliable.)

After the restart, check it loaded: open the Start menu, type `Wireshark`, right-click it, choose **Run as administrator**. On the first screen, the list of interfaces should include one or two called **USBPcap1** (and maybe **USBPcap2**). If they are missing, see "If something goes wrong" at the end. Close Wireshark again for now.

### 0.4 Make the folder for the recordings (30 seconds)

```
New-Item -ItemType Directory -Force "C:\Claude\ArtCraft\Harvesta\runs\captures"
```

### 0.5 Install API Monitor (about 5 minutes; needed for Part 6)

**API Monitor** (free, by Rohitab Batra) records the calls a program makes into Windows. Part 6 uses it to record Traktor's calls to NI's X1 driver.

1. Download the 64-bit installer, **API Monitor v2 (Alpha-r13), x64**, from the official page `http://www.rohitab.com/apimonitor`. There is no winget package for it.
2. Run the installer and accept the defaults. It installs to `C:\Program Files\rohitab.com\API Monitor`.
3. Start **API Monitor x64** once as administrator (right-click, Run as administrator). In the **API Filter** pane (top left), type `DeviceIoControl` in its search box. Check it is listed. Close API Monitor again.

---

## Part 1. Tell the two X1s apart (about 2 minutes, Traktor closed)

The script below starts with the unit whose serial number is **KOQMMTS7** and then does **MX0P8RO2**. In Traktor's current layout KOQMMTS7 runs decks A and C, and MX0P8RO2 runs decks B and D. You need to know which physical box is which.

1. Open a normal PowerShell and run:

   ```
   Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -like 'USB\VID_17CC*PID_2305*' } | Select-Object InstanceId
   ```

   It lists two lines, one ending `SN-KOQMMTS7_____` and one ending `SN-MX0P8RO2_____`.

2. Unplug **one** X1 (either one) from the laptop. Wait 3 seconds. Run the same command again. Now only one line is listed. The serial that **disappeared** belongs to the unit you are holding. Put a sticky note on it with that serial.
3. Plug it back in and wait 10 seconds. Run the command once more to see both are back.

Quick cross-check you can do at the very end (bonus step): push the left BROWSE encoder on a unit with a track selected in Traktor. The track loads into deck A for KOQMMTS7 or deck B for MX0P8RO2.

Close any other Native Instruments programs (Controller Editor, Native Access, Traktor Pro 4) and Harvesta.

---

## Part 2. Find the root hub and set up the capture (about 3 minutes)

USBPcap records one **root hub** at a time (one USB controller of the laptop). Both of your X1s hang off the same one, but the laptop has two, so pick the right one.

What Claude found on the laptop on 4 Nov (read-only): both X1s are connected through a chain of two external hubs that plug into the main USB controller's port 3. The Xone:DB2 plugs into the same main controller. So there is one root hub to capture, and it also carries the DB2's audio. **That audio is the reason to select only the two X1s**, below. Left alone, the DB2's audio would make the file gigabytes in size.

### 2.1 See which root hub the X1s are on

1. In the administrator PowerShell, run:

   ```
   & "C:\Program Files\USBPcap\USBPcapCMD.exe"
   ```

   If that path does not exist, look in `C:\Program Files\Wireshark\extcap\` for `USBPcapCMD.exe` instead.
2. It prints a numbered list of USBPcap root hubs (for example `1  \\.\USBPcap1` and `2  \\.\USBPcap2`), and under each one an indented list of the devices below it.
3. Find the number whose list contains **two entries named "Traktor Kontrol X1"** (they might show as "Unknown device" or with 17CC:2305 on some versions; if so, the number whose list also contains the Xone:DB2 is the one). Write that number down: it is your USBPcap number (call it N).
4. Press `q` to leave without capturing.

### 2.2 Set up the capture in Wireshark

1. Start Wireshark **as administrator** (right-click, Run as administrator).
2. On the first screen, find **USBPcapN**. Click the small **gear icon** next to it (its options). A dialog titled like "Extcap Interface Options" opens.
3. In that dialog:
   - **Untick** "Capture from all devices connected".
   - **Tick** "Capture from newly connected devices".
   - **Tick** "Inject already connected devices descriptors into capture data" (it may already be ticked; leave it).
   - In the device list, **tick only the two "Traktor Kontrol X1" entries.** Do not tick the Xone:DB2 or any hub. If you cannot tell which entries are the X1s, hover over them or go back to 2.1.
   - Press **Save** (or OK).
4. Open the menu **Capture, Options**. On the **Input** tab, make sure only USBPcapN has a tick in the first column. On the **Output** tab:
   - **File:** `C:\Claude\ArtCraft\Harvesta\runs\captures\x1-` followed by today's date and time, ending in `.pcapng`, for example `x1-20261104-1830.pcapng`
   - **Format:** pcapng
5. **Do not press Start yet.** First close the Options window if it is open with the Close button.

*Plan B if Wireshark does not show USBPcap:* run `USBPcapCMD.exe` as in 2.1, choose the number N, and follow its prompts: select only the two X1 entries, accept the options about descriptors and newly connected devices if they are offered, and give an output file name in the captures folder. It writes a plain `.pcap` file, not `.pcapng`. Claude's decoder reads both. Name it `x1-DATE.pcap`.

---

## Part 3. Start recording, then start Traktor (about 2 minutes)

1. In Wireshark, press **Start** (the blue shark fin, or Capture, Start). You will see packets only once something uses the X1s, so an empty list is fine.
2. Wait 5 seconds, then start **Traktor Pro 3.11.1**. This records the start-up and the LED start-up, so do not press anything on the X1s.
3. Wait until Traktor's main window is fully loaded and both X1s are lit. In Wireshark, the **Packets** counter at the bottom should now be moving. If it stays at zero, see "If something goes wrong".
4. Now **10 seconds hands off**, on both units and on the keyboard and mouse. Count them.

Keep Traktor open and empty (no tracks). Leave the Wireshark window open but do not click in it during the action script.

---

## Part 4. The action script (about 6 minutes per unit)

Do the script **twice**: first on the X1 with serial **KOQMMTS7**, then on **MX0P8RO2**. Same script both times. Do not touch the other unit while you do one. Between the two units, take 10 seconds hands off.

**Before you start each unit:** 5 seconds hands off. That is the start marker.

**How the markers work:** after every group there are 5 seconds of nothing (count "one, two, three, four, five"). Inside a group, go at a steady pace: about 2 seconds between presses, and never more than 3 seconds. Press each button firmly, let it go fully, then wait. "Left half" and "right half" are the two halves of the unit as you look at it; trust the printed labels on the unit if this description of the layout differs.

#### Round 1: every button once

**Group 1 of 15: LEFT half, FX buttons**

Press and release each button once, about 2 seconds apart, in this order:

1. LEFT half, FX section: button ON
2. LEFT half, FX section: button 1
3. LEFT half, FX section: button 2
4. LEFT half, FX section: button 3

Then **5 seconds hands off** (count "one, two, three, four, five").

**Group 2 of 15: LEFT half, FX ASSIGN buttons**

Press and release each button once, about 2 seconds apart, in this order:

5. LEFT half, FX ASSIGN row: button 1
6. LEFT half, FX ASSIGN row: button 2

Then **5 seconds hands off** (count "one, two, three, four, five").

**Group 3 of 15: LEFT half, bottom block of 8 buttons**

Press and release each button once, about 2 seconds apart, in this order:

7. LEFT half, bottom block, row 1 left: IN
8. LEFT half, bottom block, row 1 right: OUT
9. LEFT half, bottom block, row 2 left: BEAT <
10. LEFT half, bottom block, row 2 right: BEAT >
11. LEFT half, bottom block, row 3 left: CUE / REL
12. LEFT half, bottom block, row 3 right: CUP / ABS
13. LEFT half, bottom block, row 4 left: PLAY
14. LEFT half, bottom block, row 4 right: SYNC

Then **5 seconds hands off** (count "one, two, three, four, five").

**Group 4 of 15: LEFT half, push the two encoders**

Press and release each button once, about 2 seconds apart, in this order:

15. LEFT half, BROWSE encoder: push it down like a button
16. LEFT half, LOOP encoder: push it down like a button

Then **5 seconds hands off** (count "one, two, three, four, five").

**Group 5 of 15: RIGHT half, FX buttons**

Press and release each button once, about 2 seconds apart, in this order:

17. RIGHT half, FX section: button ON
18. RIGHT half, FX section: button 1
19. RIGHT half, FX section: button 2
20. RIGHT half, FX section: button 3

Then **5 seconds hands off** (count "one, two, three, four, five").

**Group 6 of 15: RIGHT half, FX ASSIGN buttons**

Press and release each button once, about 2 seconds apart, in this order:

21. RIGHT half, FX ASSIGN row: button 1
22. RIGHT half, FX ASSIGN row: button 2

Then **5 seconds hands off** (count "one, two, three, four, five").

**Group 7 of 15: RIGHT half, bottom block of 8 buttons**

Press and release each button once, about 2 seconds apart, in this order:

23. RIGHT half, bottom block, row 1 left: IN
24. RIGHT half, bottom block, row 1 right: OUT
25. RIGHT half, bottom block, row 2 left: BEAT <
26. RIGHT half, bottom block, row 2 right: BEAT >
27. RIGHT half, bottom block, row 3 left: CUE / REL
28. RIGHT half, bottom block, row 3 right: CUP / ABS
29. RIGHT half, bottom block, row 4 left: PLAY
30. RIGHT half, bottom block, row 4 right: SYNC

Then **5 seconds hands off** (count "one, two, three, four, five").

**Group 8 of 15: RIGHT half, push the two encoders**

Press and release each button once, about 2 seconds apart, in this order:

31. RIGHT half, BROWSE encoder: push it down like a button
32. RIGHT half, LOOP encoder: push it down like a button

Then **5 seconds hands off** (count "one, two, three, four, five").

**Group 9 of 15: Centre: SHIFT and HOTCUE**

33. SHIFT: press and release once
34. HOTCUE: press and release once (HOTCUE mode turns on)
35. HOTCUE: press and release again (HOTCUE mode turns off)

Note: SHIFT and HOTCUE are never pressed together.

Then **5 seconds hands off** (count "one, two, three, four, five").

#### Round 2: the eight knobs

**Group 10 of 15: LEFT half, the four FX knobs**

One knob at a time, in this order. Move it fully left, slowly (about 3 s) to fully right, slowly back to fully left. Rest about 2 s before the next knob:

36. LEFT half, FX section: DRY/WET knob
37. LEFT half, FX section: knob 1
38. LEFT half, FX section: knob 2
39. LEFT half, FX section: knob 3

Then **5 seconds hands off** (count "one, two, three, four, five").

**Group 11 of 15: RIGHT half, the four FX knobs**

One knob at a time, in this order. Move it fully left, slowly (about 3 s) to fully right, slowly back to fully left. Rest about 2 s before the next knob:

40. RIGHT half, FX section: DRY/WET knob
41. RIGHT half, FX section: knob 1
42. RIGHT half, FX section: knob 2
43. RIGHT half, FX section: knob 3

Then **5 seconds hands off** (count "one, two, three, four, five").

#### Round 3: the four encoders (turning)

**Group 12 of 15: LEFT half, turn the two encoders**

One encoder at a time, in this order. One full turn clockwise, rest 2 s, one full turn anticlockwise. Do not push it:

44. LEFT half, BROWSE encoder
45. LEFT half, LOOP encoder

Then **5 seconds hands off** (count "one, two, three, four, five").

**Group 13 of 15: RIGHT half, turn the two encoders**

One encoder at a time, in this order. One full turn clockwise, rest 2 s, one full turn anticlockwise. Do not push it:

46. RIGHT half, BROWSE encoder
47. RIGHT half, LOOP encoder

Then **5 seconds hands off** (count "one, two, three, four, five").

#### Round 4: SHIFT held

**Group 14 of 15: SHIFT held while pressing three buttons**

48. Press and HOLD SHIFT (keep holding until the last line of this group)
49. While holding SHIFT: press and release LEFT PLAY
50. While holding SHIFT: press and release LEFT SYNC
51. While holding SHIFT: press and release LEFT CUE / REL
52. Let go of SHIFT

Note: Hold SHIFT for about 2 s before the first press and 2 s after the last press.

Then **5 seconds hands off** (count "one, two, three, four, five").

#### Round 5: HOTCUE toggled

**Group 15 of 15: HOTCUE toggled, with three buttons pressed in HOTCUE mode**

53. Press and release HOTCUE (HOTCUE mode on); wait 2 s hands off
54. In HOTCUE mode: press and release LEFT IN
55. In HOTCUE mode: press and release LEFT OUT
56. In HOTCUE mode: press and release LEFT BEAT <
57. Press and release HOTCUE again (HOTCUE mode off)

Then **5 seconds hands off** (count "one, two, three, four, five").

**After the last group of the unit:** 5 seconds hands off, then take 10 seconds before the next unit.

When both units are done, go to Part 5.

---

## Part 5. Finish and hand over (about 3 minutes)

### Bonus (only if you are on time, about 2 minutes)

This shows the lights doing real work. Turn the DB2 master or your headphones right down first.

1. In Traktor, click any track in the browser list.
2. On **KOQMMTS7**, push the **left BROWSE encoder**. The track loads into deck A (that also confirms the label on this X1; if it loads into deck B, your sticky notes are swapped, so tell Claude).
3. Press the left **PLAY** button, let it play for 15 seconds, press **PLAY** again to stop.
4. Repeat on **MX0P8RO2**, which should load into deck B.

### Stop and save

1. Close Traktor normally (File, Exit). Wait 5 seconds. This records the shut-down light state.
2. In Wireshark, press **Stop** (the red square). The file is already being saved in the captures folder, so there is nothing else to save.
3. Close Wireshark.
4. Check the file exists: in PowerShell run

   ```
   Get-ChildItem "C:\Claude\ArtCraft\Harvesta\runs\captures" | Select-Object Name, Length
   ```

   A good file is **a few megabytes**, and certainly under 200 MB. If it is over 500 MB, the Xone:DB2 was probably included. Tell Claude; you do not need to redo anything yet.
5. Optional: open Notepad, type which groups you had to repeat, and save it as `x1-DATE-notes.txt` in the same folder.

### How the file gets to Claude

You do not need to copy or send anything. The files stay in `C:\Claude\ArtCraft\Harvesta\runs\captures\` on the laptop (the USB recording now, the driver-call recording after Part 6). Leave the laptop switched on, awake and on the network. Claude fetches the files over SSH, decodes them on the mini PC, and reports back:

- the button, knob and encoder map;
- the LED frames;
- how each NI driver call lines up with the USB traffic.

Now do Part 6 straight away.

---

## Part 6. The driver-call recording (about 8 minutes)

This records Traktor's calls into NI's X1 driver, with the USB recording running alongside so Claude can line each call up with the USB traffic it caused. API Monitor slows Traktor down a little; that is expected.

### 6.1 Start a second USB recording

1. Start Wireshark as administrator again. Its gear settings from Part 2 are remembered (only the two X1s ticked); open the gear dialog once to check.
2. **Capture, Options, Output:** file `C:\Claude\ArtCraft\Harvesta\runs\captures\x1-DATE-driver.pcapng` (same date and time style as before, ending in `-driver`).
3. Press **Start**.

### 6.2 Set up API Monitor

1. Start **API Monitor x64** as administrator.
2. In the **API Filter** pane (top left), type each name below in the search box and **tick** it:
   - `DeviceIoControl`
   - `CreateFileW`
   - `GetOverlappedResult`
   - `CancelIo`
   - `SetupDiGetDeviceInterfaceDetailW`
   Only these five. Ticking whole groups makes the recording huge.
3. In the **Monitored Processes** pane, click **Monitor New Process**. Choose:
   - **Process:** `C:\Program Files\Native Instruments\Traktor Pro 3\Traktor.exe`
   - **Attach Using:** leave the default (Static Import).
   - Press **OK**. Traktor starts under API Monitor. The **Summary** pane fills with calls.
4. Wait until Traktor is fully loaded and both X1s are lit, then 10 seconds hands off.

### 6.3 The short script (on KOQMMTS7 only)

Same rules as Part 4: about 2 seconds between presses, 5 seconds hands off after each group.

**Group A: four buttons:** LEFT PLAY, LEFT SYNC, LEFT FX ON, LEFT IN. Then 5 seconds hands off.

**Group B: one knob:** LEFT DRY/WET, fully left to fully right and back, slowly. Then 5 seconds hands off.

**Group C: one encoder:** LEFT BROWSE, one full turn clockwise, then one anticlockwise. Then 5 seconds hands off.

**Group D: modes:** SHIFT press and release; HOTCUE press and release (on); HOTCUE press and release (off). Then 5 seconds hands off.

**Group E: lights doing real work:** turn the DB2 master down first. Click a track in Traktor's browser, push LEFT BROWSE to load it, press LEFT PLAY, wait 10 seconds, press LEFT PLAY again. Then 5 seconds hands off.

### 6.4 Stop and save

1. Close Traktor normally (File, Exit) and wait 5 seconds.
2. In API Monitor: **File, Save As**, file `C:\Claude\ArtCraft\Harvesta\runs\captures\x1-DATE-driver.apmx64`. Then close API Monitor.
3. In Wireshark press **Stop**, then close it.
4. Tell Claude "driver recording saved".

If API Monitor cannot start Traktor (an error, or Traktor closes at once), try **Attach Using: Remote Thread (Extended)** once. If that fails too, skip Part 6 and tell Claude: the USB recording is still useful, and Claude has another way to learn the driver calls.

---

## Afterwards (optional)

USBPcap can stay installed. To remove it later: `winget uninstall --id desowin.USBPcap` in an administrator PowerShell, then restart. Wireshark and API Monitor each have their own entry in Settings, Apps.

---

## If something goes wrong

- **No USBPcap1 or USBPcap2 in Wireshark.** Restart Windows if you have not. Then run the USBPcap installer again (`winget install --id desowin.USBPcap --source winget --exact`) *after* Wireshark is installed, and restart once more.
- **Wireshark says it has no permission, or lists no capture interfaces.** Close it and start it with right-click, Run as administrator.
- **The X1s are not in USBPcap's device list.** They were plugged in before the driver loaded. Restart Windows, or unplug and replug each X1, then open the gear dialog again.
- **Traktor does not show the X1s, or they are dark.** Close Traktor. Unplug and replug both X1s, wait 10 seconds, start Traktor again. If it still fails, stop here and tell Claude. As a last resort, uninstall USBPcap (command above), restart, and use the restore point.
- **Packets stay at zero in Wireshark after Traktor starts.** You probably selected a different root hub. Go back to 2.1, check the number, and redo 2.2 with the right one.
- **The file grows by tens of megabytes per minute.** The DB2 is being recorded. Stop, and redo 2.2 selecting only the two X1 entries.
- **You pressed SHIFT and HOTCUE together.** The unit may now be in MIDI mode (the HOTCUE light turns green). Press SHIFT and HOTCUE together again to switch back, tell Claude, and carry on with that group redone.
- **Anything else.** Stop, do not guess, and tell Claude what you saw. A partial recording is still useful.
