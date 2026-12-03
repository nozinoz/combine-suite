# Laptop session, 5 Nov 2026 (afternoon): v0.3 install, then the X1 capture

One sitting at the laptop, about 1 hour 15 minutes. Part A installs v0.3 and runs the acceptance tests for HV-001 to HV-005. Part B is the X1 capture for HV-008. Claude watches over SSH and tells you when to go on.

Keep this chat (Harvesta-dev) open on your phone or the mini PC. Say "ready for X" at the steps marked **Tell Claude**.

## Before you start (5 minutes)

1. **Finish CAPTURE.md Part 0.** Claude did most of it over SSH on 5 Nov:
   - Done by Claude: Wireshark 4.6.9, API Monitor (Start menu > **API Monitor x64**), the captures folder, and a restore point.
   - Left for you: USBPcap's driver would not install remotely. Double-click **USBPcapSetup-1.5.4.0.exe** on the desktop and accept the defaults, including the driver.
   - Then **restart the laptop**. USBPcap only attaches after a restart.
2. Close Harvesta and Traktor if either is open.
3. Plug in the Xone:DB2 and both X1s as usual.

## Part A: v0.3 install and updates (about 30 minutes)

### A1. Install (HV-002, HV-003, HV-004)

1. Double-click **Harvesta-PRO-Setup-v0.3.exe** on the desktop.
2. **System check:** the Xone:DB2 should be green ("Connected, and its ASIO driver is installed"), with 2 Kontrol X1s found. Note anything amber or red.
3. **Options:** leave the folder as `C:\Program Files\Harvesta`. Keep the Start menu shortcut.
4. **Install:** Windows asks for permission once. Click **Yes**.
5. **Done:** finish. Start Harvesta PRO from the **Start menu**.
6. Check:
   - Help > About says **Version 0.3**.
   - Settings > Apps lists **Harvesta PRO 0.3**.

### A2. Install over itself (upgrade path)

1. Quit Harvesta.
2. Run the Setup again. It should find the copy already installed and install over it, with no error.
3. Start Harvesta PRO from the Start menu: still 0.3.

### A3. Update at next start (HV-001, HV-005)

1. **Tell Claude:** "ready for updates". Claude starts a test update server on the laptop, offering a version **0.3.98**.
2. Start Harvesta. In Preferences > Global Settings > Updates, choose **Install at next start**.
3. Leave it for about 1 minute. Help > About should show that 0.3.98 is downloaded and ready.
4. Quit Harvesta, then start it from the Start menu.
5. Pass when:
   - **no Windows permission prompt** appears;
   - Help > About says **0.3.98**;
   - Settings > Apps says **0.3.98**.

### A4. Remind me to install (HV-001, HV-005)

1. **Tell Claude:** "next update". The server now offers **0.3.99**.
2. In Preferences > Global Settings > Updates, choose **Remind me to install**. Quit and start Harvesta again.
3. Within about a minute a blue reminder appears, as long as no deck is playing. Click **Later**: it goes away.
4. Quit and start Harvesta again: the reminder comes back.
5. Click **Install and restart**.
6. Pass when:
   - Harvesta reopens by itself with **no Windows prompt**;
   - Help > About says **0.3.99**;
   - Settings > Apps says **0.3.99**.

### A5. Uninstall and the real install

1. Quit Harvesta. In Settings > Apps, uninstall **Harvesta PRO**, choosing to **keep** your settings and collection.
2. Check:
   - The Start menu entry is gone.
   - `C:\Program Files\Harvesta` is gone. It may take a few seconds.
3. **Tell Claude:** "uninstalled". Claude stops the test server and removes the test update address.
4. Run **Harvesta-PRO-Setup-v0.3.exe** once more. This is the copy you keep.
5. Start Harvesta: your collection and settings are still there.

## Part B: X1 capture (about 35 minutes)

Close Harvesta first, because Traktor needs the DB2.

Follow `tools\x1-capture\CAPTURE.md` on the laptop, from **Part 1**. Part 0 should already be done.
- Parts 1 to 5 are the USB recording.
- Part 6 is the driver-call recording with API Monitor.

**Tell Claude** "capture saved" after Part 5, and "driver recording saved" after Part 6.

Golden rules:
- Never press SHIFT and HOTCUE together.
- Don't change the X1s' driver.

## Part C: side by side with Traktor (about 15 minutes, if there is time)

Harvesta v0.3 and Traktor open one at a time, the same layout in both. For each step, say "same" or what differs. Claude writes it down.

### C1. Decks Layout page (HV-015)

1. **4 decks everywhere.** In each layout (Mixer, Extended, Essential, Browser), switch Show Deck C & D on, then off. In Harvesta this is Decks: 4 Decks / 2 Decks.
2. **Deck sizes.** Change Size A & B and Size C & D. The main screen should change at once.
3. **Per layout.** Change Grid Mode and Show Cover Art in one layout, switch to another layout, and come back. Each layout should keep its own choice.
4. **Restart.** Quit and start again. Everything is as you left it.

### C2. Mixer page (HV-016)

1. In the Mixer layout, tick EQ + Fader, Filter + Key + Gain + Cue + Balance, and Crossfader off and on. Then do the same in Extended.
2. Switch Output Routing > Mixing Mode to **External**. Faders, cue, balance and the crossfader should go grey and stay in place, in Harvesta and in Traktor. Switch back to Internal.
3. Change the crossfader Smooth/Sharp. Quit, start again, and check it was kept.
4. With a track playing, tick a few Mixer boxes. The sound must not drop.

### C2b. Tempo fader off (HV-025), Traktor only

In Traktor, Preferences > Decks Layout > Tempo Fader: untick deck A. Take a photo or screenshot of deck A. Claude needs to see whether the track info and the transport row also widen into the fader's place. Then tick it again.

### C3. Loop off (HV-018), Traktor 3.11.1 for the notes

1. Play a track and press loop **4**: a loop starts. Press **4** again.
   - In Harvesta, the loop switches off and the track plays on.
   - In Traktor 3.11.1, note whether the loop stays on or goes off.
2. While looping, press **8**: the loop changes to 8 beats.

**Tell Claude:** the result of each step. Claude marks the items "accepted" only on your word.
