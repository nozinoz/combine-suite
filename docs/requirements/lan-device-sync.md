# Requirement Spec: Whole-Library Export & LAN Device-to-Device Sync

**Status:** Draft  
**Date:** 2026-12-06  
**Scope:** `apps/crate`, `apps/decks`, **Combine Link** (system tray app), `crates/combine-sync` (proposed)

---

## 1. Problem & User Scenario

> "I curate a library of music on my mini PC, then I want to play a gig on my YOGA, so I'd need to export the whole library over to the YOGA... It would be nice to be able to point at a network-connected laptop and say, 'Put this on that device.' And then on the YOGA on the laptop, I should see a notification saying, 'Do you want to download these playlists? Where do you want to put them?' and then begin the transfer."  
> — User request (2026-12-06)

### Goals
1. **Whole-Library Export**: Add a `Whole Library` export scope alongside single tracks, playlists/crates, and gigs.
2. **LAN Device-to-Device Sync**: Allow a sender running **Combine Crate** (e.g., Mini PC) to discover and push an export directly to a receiver running **Combine Crate** or **DECKS** (e.g., YOGA laptop) on the same local network.
3. **Interactive Receiver Confirmation**: The receiving device must prompt the user to accept/decline the incoming transfer and choose the destination folder before any files are written.

---

## 2. Functional Requirements

### 2.1 Whole-Library Export
- **Scope Option**: Export screen (`apps/crate/src/app/export_page.rs`) includes `Whole Library` in addition to `Tracks`, `Playlists`, and `Gig`.
- **Contents**:
  - All audio tracks in the active library database.
  - All playlists, DJ crates, and gigs.
  - Track metadata: BPM, key, beatgrids, cue points, loops, ratings, tags, and cached artwork (`art-cache`) / waveforms.

### 2.2 Combine Link (System Tray App & LAN Discovery)
- **System Tray Daemon**: **Combine Link** runs as a lightweight system tray app (similar to a VPN client) on both the Mini PC and YOGA, so devices can discover and receive transfers even when Crate or DECKS is closed. Library/gig sync sits alongside Combine Link's core live-connectivity roles (audio streams, MIDI, telemetry/clock, and **Combine Assist**).
- **mDNS Advertisement**: Combine Link advertises `_combine-sync._tcp.local.` on the LAN, exposing:
  - Device hostname / friendly name (e.g., `Mini PC`, `YOGA`)
  - Installed apps (`Crate`, `DECKS`)
  - Protocol version & device ID
- **Trust / Pairing**: First-time connection between two devices shows a short 4–6 digit confirmation code (or "Always trust this device on LAN" toggle) in the tray popover.

### 2.3 Transfer Protocol (Manifest → Confirm → Delta Stream)
1. **Manifest Handshake**: Sender transmits a lightweight JSON manifest containing:
   - Sender device name & app
   - Export scope (`Whole Library`, `Gig`, `Playlists`, `Tracks`)
   - List of gig/playlist names, total track count, and total payload size
   - Per-track content hash (or size + mtime) for deduplication
2. **Receiver Prompt**: Receiver displays a modal/notification; transfer blocks until the user clicks **Accept** (or **Decline**).
3. **Delta Check**: Receiver compares the manifest against its local library and responds with the list of missing/changed files.
4. **Atomic Stream**: Sender streams only missing audio files, artwork, and waveforms over TCP/HTTP. Receiver writes to `.tmp` files and atomically renames after hash/size verification (never touching existing live audio files).
5. **Direct Shared SQLite Import**: Combine Link imports the remapped track paths, playlists, gigs, cues, loops, and beatgrids **directly into the shared SQLite library database** (whether Crate/DECKS is open or closed), and notifies any running Crate/DECKS instance via local IPC to refresh.

---

## 3. UI Design

### 3.1 Sender UI (Mini PC — Crate Export Page)
In `apps/crate/src/app/export_page.rs`:
- **Source / Scope Selector**:
  - `[ ] Whole Library` (shows total tracks & size)
  - `[ ] Gigs` (multi-select)
  - `[ ] Playlists / Crates` (multi-select)
- **Destination Selector**:
  - Existing targets: `Local Folder`, `USB Drive`, `Serato / Rekordbox / NML / VDJ`
  - New target: **`Send to Device (LAN)`**
    - Lists discovered devices with status badge, e.g.:
      - `● YOGA (DECKS) — 192.168.1.42`
      - `● Studio-PC (Crate) — 192.168.1.18`
    - Primary action button: **`Send to YOGA`**
- **Progress View**:
  - Shows `"Waiting for YOGA to accept..."` → `"Sending 42 / 142 tracks (1.1 GB / 2.4 GB)"` → `"Transfer complete"`.

### 3.2 Receiver UI (YOGA — Combine Link System Tray App)
- **Tray Popover**: Lists online devices (`Mini PC ● Online`), active/recent transfers, and default incoming folder setting.
- **Incoming Transfer Modal / Notification**:
  - **Title**: `Incoming Library Transfer from Mini PC`
  - **Summary**:
    - Scope: `1 Gig ("Saturday Club") + 4 Playlists` (or `Whole Library`)
    - Size: `142 tracks · 2.4 GB` (`38 new tracks to download, 104 already on device`)
  - **Destination Folder**:
    - Default: `C:\Users\<user>\Music\Combine\Incoming\` (or last used folder)
    - `[Browse...]` button to pick a custom folder
  - **Actions**:
    - `[Decline]` (cancels transfer cleanly)
    - `[Accept & Download]` (begins delta transfer)
- **Progress & Completion**:
  - Non-blocking progress bar in the status bar/toast.
  - On completion: `"Ready for gig — 142 tracks imported"` with a quick-open link to the transferred Gig/Playlist.
