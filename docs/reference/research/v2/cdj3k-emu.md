# cdj3k-emu (nsaintot/cdj3k-emu) - research note

Source: https://github.com/nsaintot/cdj3k-emu , read via GitHub API + raw files on 2026-11-16. Nothing was cloned, built or run. Evidence is from README.md, NOTICE, docs/*.md, the git tree, guest/deck_shim/core/link.c, tests/e2e. Not every source file was read; where docs are silent this note says so.

## 1. What it is
A desktop app (macOS, Linux, Windows) that boots a real Pioneer CDJ's own firmware inside QEMU and shows the deck's main LCD, jog LCD, jog wheel, buttons, faders, USB slot, PC-Link and Pro DJ Link network in a native window. So it is firmware-in-VM emulation, not a reimplementation. Models: CDJ-3000 (RK3399, 9 in), CDJ-3000X (RK3399, 10.1 in), CDJ-1500X (RK3566). Firmware 3.00+ only (1.x/2.x use Renesas G2M, see docs/g2m-renesas.md).

How:
- QEMU aarch64-virt with vanilla Linux 6.6 kernel (guest/kernel-patches/01..04 + cdj3k-emu-kernel.config), `-smp 6`.
- Custom guest kernel modules (guest/modules): `subucom_virt` (emulates the SPI sub-CPU), `virtio_snd` (audio), `udev_usb1`.
- `deck_shim.so` (guest/deck_shim/core/*.c): LD_PRELOAD library that fakes the Rockchip DRM/KMS and routes jog LCD pixels over ivshmem to an egui texture; also clock.c, link.c (see 3).
- 21 QEMU patches (qemu/patches, incl. CoreAudio/PipeWire/WASAPI "bypass" audio, ivshmem) plus qemu/shim/cdj3k_emu_shim.c.
- initramfs-patch/patch-rootfs.d/*.sh patches the user's own firmware rootfs (dropbear SSH, mounts, usb gadget, mods runner...).
- The deck's player app runs as systemd unit EP122 (CDJ-3000) / EP145 (3000X) / EP166 (1500X) on the guest.

What the user must supply: their own firmware `.UPD` file (plus decryption key if required). No firmware is shipped; NOTICE says redistributing it is the redistributor's problem. An in-app wizard decrypts it locally (crates/cdj3k-emu-firmware: luks.rs, fit.rs, cpio.rs, extract.rs, initramfs.rs; tools/upd-decrypt) and builds a per-slot 29.1 GB sparse eMMC qcow2. The CDJ cabinet.img (LUKS, holds Widevine keys + Device Library Plus key file) is re-keyed to the emulated SoC serial. No hardware needed. ~8 GB RAM for two instances. Apple silicon (HVF) and aarch64+KVM run at full speed; x86 uses TCG (slow). Windows arm64 can use WHPX.

## 2. Language, size, licence, activity, maturity
- Rust workspace, 10 crates: app/cdj3k-emu plus crates cdj3k-emu-{panel, streams, platform, control, ui, runtime, storage, firmware, update}. Guest side is C (kernel modules, shim, cfgd, devd, pc_link_bridge) and shell. UI is egui (patched winit). version 0.2.0, Rust 1.95. Repo size about 65 MB (assets, icons).
- Licence: original code dual Apache-2.0 OR MIT. GPL-2.0-or-later for guest/modules, kernel-patches, qemu/patches, qemu shim. Fonts Nimbus Sans (AGPL-3 + font exception). NOTICE: not affiliated with AlphaTheta/Pioneer.
- Activity: created 2026-05-09, last push 2026-11-12, 87 commits, 365 stars, 40 forks, 1 open issue. Contributors: nsaintot 84, 9c5s 2, erhan- 1 (effectively a single-author project). Auto-update + signed releases + CI + e2e scenarios (tests/e2e/scenarios/*.ctl).
- Maturity: boots, plays, Pro DJ Link works between instances. Known limits (README): not bit-perfect audio, 30-80 ms latency, occasional pops, no jog torque feedback, Service Mode flaky, no UAC2 USB audio, **LINK MODE (rekordbox over network) does not work**, **PC-Link rekordbox blocked by HID probing**. Active, fast-moving, young (6 months).

## 3. Pro DJ Link
It does not implement the protocol itself. The real firmware does, running in the VM. The emulator only provides L2 network (docs/network.md): user-mode NAT (default, useless for sync), vmnet bridged/host (macOS), TAP/macvtap (Linux), TAP-Windows6 (Windows). Real DJPL needs L2 broadcast, so bridged mode is required to talk to real CDJs or between emulated decks.
- Emulated decks do see each other: tests/e2e/scenarios/link-two-decks.ctl checks deck 2 lists deck 1's USB over PRO DJ LINK (i.e. the firmware's dbserver/NFS-style media sharing works inside the guest).
- Beat sync, master/slave handoff, BPM, ABS_POS, PLAYER_STATUS are documented as working (README research goal; docs/alc.md).
- Protocol facts leaked by guest/deck_shim/core/link.c (reading only): broadcast UDP ports 50001 (ABS_POS every ~3 ms, BEAT, MIXER_VOLUMES per comments) and 50002 (PLAYER_STATUS, others); packet magic prefix is the 10 bytes `Qspt1WmJOL` (matches the known Pro DJ Link header); packets <= 1500 B. The firmware thread handling incoming link is named `OptFstUdpServer`; EP122 opens/sends/closes one socket per broadcast. Slaves use packet arrival time as the beat-phase reference (important for any sync implementation). The code does not parse payloads.
- Not covered by docs: dbserver port/messages, NFS, packet layouts. A rekordbox on the same machine cannot see the deck (macvtap limit). No rekordbox-to-emulated-deck link mode.
- ALC (docs/alc.md): delays DJPL broadcasts (master) or shifts the OptFstUdpServer clock (slave, hooks clock_gettime/gettimeofday) by audio pipeline latency, because audio is ~50 ms behind the firmware beat position.
- Useful as a test bench for Harvesta: a real CDJ firmware to check a future Harvesta DJPL implementation against (V2-067/069), capturing packets between slots.

## 4. USB / rekordbox export
No parser in this repo. It passes a USB image/physical disk to the guest (QMP hot-swap, docs/storage.md; virtual image = MBR exFAT labelled REKORDBOX); the firmware reads export.pdb / ANLZ itself. A grep of the tree paths and Cargo.toml found no rekordcrate, pdb, anlz or waveform code. tests/e2e/fixtures/make-tracks.py only creates three WAVs (44.1 kHz, sine + 1 kHz click per beat at 120/128/90 BPM), no export database. Docs mention the "Device Library Plus key file" in cabinet.img (so firmware 3.x supports the newer encrypted Device Library Plus format; docs say the rekordbox cache lives on the userdata partition mounted at /mnt, but not where the library DB is).
Value for Harvesta: an oracle, i.e. put your own generated export on a virtual USB and see whether a real CDJ-3000 firmware accepts it and what it shows (cues, beatgrid, phrases, waveforms). Not a source of format specs.

## 5. Audio
Firmware's audio is untouched: the player is a JUCE app (SCHED_FIFO 98, pinned core) writing S32 stereo at 96 kHz to ALSA `/dev/snd/pcmC0D0p`; guest driver virtio_snd (64-frame period) -> QEMU bypass ring (128 KiB lock-free) -> CoreAudio/PipeWire/WASAPI with soft PLL (+-0.5 %). Docs state nothing about keylock, time-stretch algorithm, jog/pitch curves or sound character beyond "micro-pops on loud transients" (firmware, out of scope) and jog brake time follows the `jog_adjust` rotary. No modelling by the emulator. The real firmware is a black-box reference for keylock/jog behaviour you could A/B (record the output with identical tracks), but that needs REA/capture, not this repo's code.

## 6. Controls
Emulates the deck's front panel, not general controllers: SPI sub-CPU protocol (docs/subucom.md): 64-byte frames, ~850 Hz poll, SPI mode 3 at 3.2 MHz, CRC-16/X-25 (poly 0x8408, init/xorout 0xFFFF) on bytes 62-63, button bitmasks, jog position (u16 LE) + inverted velocity (0xFFFF = stopped) + touch byte (0x03 press, 0x04 idle, 0x0C turning), 12 capacitive channels (baseline ~0xD5), tempo slider u16 (dead band ~0x7F50-0x7FD0), touch LCD coordinates, LED PWM/RGB on the return. Mouse/touch drive it through egui (jog drag, ring bend, scroll, latch buttons). Explicitly "an external MIDI controller can't drive the SPI bus". PC-Link (USB-B) emulation exposes HID + MIDI to macOS apps (djay, Traktor) via IOHIDUserDevice and CoreMIDI plugin (tools/midi-driver); gadget IDs 0x2B73:0x002F (CDJ-3000), 0x2B73:0x004E (3000X); HID report 64/64 B (3000) or 256/1024 B (3000X). Direct value for HV-091 (Pioneer hardware as controller): a documented HID/MIDI identity and report sizes, though the report contents are not in the docs (they sit in guest/pc_link_bridge and crates/cdj3k-emu-streams, not read).

## 7. Dependencies
QEMU (GPL), Linux 6.6, socket_vmnet, dropbear, musl, LZ4, BusyBox/glibc/libdrm/ALSA/Xorg in guest, Nimbus Sans fonts, Apple frameworks. Rust crates not listed in the fetched Cargo.toml (Cargo.lock is 137 KB, not read). No rekordcrate, beat-link, Kaitai in the visible material. Mods ecosystem: separate project "cdj3k-mods" (Smart/Gate/Preview cues, themes, STEMS, X-PAD) installed as LD_PRELOAD .so + loader.sh, see docs/mods.md.

## 8. What it reveals about CDJ-3000 internals
- SoC Rockchip RK3399 (3000/3000X), RK3566 (1500X); sub-CPU separate micro-controller; EP122/EP145/EP166 are firmware app names; Linux + systemd + Xorg + ALSA; player app is a JUCE app (audio doc); display 1280x720 (3000) and 1280x800 (3000X portrait panel, rotated); U-Boot env with CRC32; eMMC GPT with firmware-a/b, settings (ext4 64 MiB at /home/root/settings), userdata (~28 GB at /mnt, rekordbox cache); firmware updates are LUKS1-encrypted `.UPD`; cabinet.img LUKS holds Widevine + Device Library Plus keys (passphrase from U-Boot `model` + SoC serial).
- Analysis algorithms, waveform/beat-grid rendering, phrase handling: not documented; they are inside the proprietary binary.

## Most useful for Harvesta / Combine Pro
1. DJPL facts: UDP 50001/50002, magic `Qspt1WmJOL`, slaves phase-lock on packet arrival time, 3 ms ABS_POS cadence (guest/deck_shim/core/link.c, docs/alc.md, docs/network.md). Feeds V2-067/069.
2. Test oracle: a real CDJ-3000 firmware that will happily mount an export Harvesta/Crate writes (V2-019, V2-030) and join a DJPL network with Harvesta for packet capture. Costs: needs the user's own .UPD, ~29 GB per slot; no new hardware.
3. PC-Link HID/MIDI identity and report sizes for HV-091 (VID 0x2B73, PID 0x002F / 0x004E), plus the subucom protocol as a hardware map of the deck.
4. Pioneer firmware reveals Device Library Plus is in use on 3.x (relevant to Crate importers: not only export.pdb).
5. Ideas: ALC (latency compensation for synced decks), multi-slot headless e2e testing with a control API on TCP 4400+slot (docs/control-api.md) and screenshot-diff tests (tests/e2e), mod/plugin loader concept.
Caveats: do not copy code (dual Apache/MIT with GPL parts; user rule says licensing is handled by user + lawyer). It contains no format parsers, so it does not replace rekordcrate. Using it means decrypting Pioneer firmware, a legal point for the user and lawyer, not for this note.
