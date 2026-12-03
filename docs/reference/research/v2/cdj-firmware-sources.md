# CDJ firmware sources: cdj3k-root, TriMixxx, AlphaTheta GPL archives

Date: 2026-11-16. Read-only research for V2-098 to V2-102 (V2-101 is the emulator test rig).
Tags: [V] means verified from a fetched file. [I] means inferred. [?] means not found.

Short answer for V2-101: none of the three sources fixes the 29 GB eMMC or the slow x86 TCG
directly. The one archive that was small enough to fetch (CDJ-3000 v1.50) is the old Renesas
generation, which cdj3k-emu deliberately does not support. The practical levers (smaller userdata
partition, host with an aarch64 hypervisor) are listed in section 4.

---

## 1. emmaworley/cdj3k-root

What it is [V]: MIT-licensed, 1 commit, about 120 stars. Release v3.14 (2024-10-03) ships
`CDJ3Kv000.UPD`, 34.3 MB. It is built for official firmware v3.14 only. The repo says it contains no
Pioneer code. Building needs the firmware AES-256 key (`aes256.key`), which the repo does not supply.
Only 5 small shell scripts, a Makefile and a CRC script are in the repo (about 8 KB). I read all of
them. I did not download or run the release file.

### How root is gained (the update format) [V]
- A `.UPD` is a genisoimage ISO (Rock Ridge + Joliet). It carries an inner `images/CDJ3K-RK3399.iso`
  and the scripts.
- The ISO is re-encrypted as LUKS1 (`aes-xts-plain64`, 512-bit key, keyfile `aes256.key`, 32 MB header
  headroom).
- A trailer is appended: the ASCII string `XDJ-RR0.00\0` plus a CRC32 (little-endian) of the whole
  file. So the UPD container is `LUKS(ISO) + magic string + crc32`.
- The deck's updater runs `usb_update.sh <iso_mountpoint> <language>` from the mounted ISO.
- `usb_update.sh` does not flash anything. It writes `phase1.sh` as `scripts/apl_start.sh`, plus
  `phase2.sh`, `payload.sh`, `.unroot.sh` and the user's `authorized_keys`, into a `pdj.tar.gz` on an
  overlay partition. It then shows the stock progress screen (`gui_image D007 <lang>`).
- On the next boot the stock `/home/root/scripts/apl_start.sh` runs from that overlay.
  - Phase 1 swaps the app launcher.
  - Phase 2 prepends `systemctl start sshd.socket; systemctl start dropbear` to `apl_start.sh`.
  - The result is a persistent root SSH with the user's keys.
- Unroot: `rm /mnt/pdj.tar.gz`.

### What this reveals about the firmware [V]
- OS: systemd Linux, bash, `/proc`, `/sys/class/vtconsole`, `openvt`. Two board families are handled
  by the same script:
  - Renesas model: overlay partition `/dev/mmcblk0p5`.
  - Rockchip model (RK3399, CDJ-3000 fw 3.x): overlay partition `/dev/mmcblk1p8`, so partition 8 is
    the overlay.
- The overlay is mounted at `/mnt` and holds `pdj.tar.gz`. This matches the emulator's partition 8
  ("userdata", `/mnt`).
- Process and binary names from the scripts:
  - Player app: `/home/root/pdj/EP<digit>`, a single binary. The emulator README calls the code base
    "EP122" (Renesas) and "EP145" (current).
  - Boot hook: `/home/root/scripts/apl_start.sh`.
  - Display helper: `gui_image <code> <lang>`, used for the update progress screen. On the Renesas
    build it is killed or restarted around Xorg; on Rockchip it is `pkill`ed first.
  - Service: `xserver-nodm` (Xorg display manager, Renesas build only).
  - Services present: `sshd.socket` and `dropbear`. Both are present in the image but disabled in
    shipping firmware (the GPL recipe also deletes the sshd units).
- Pioneer data lives in `/home/root` (`pdj`, `scripts`, `settings`). The settings partition is
  `/home/root/settings` (from cdj3k-emu storage docs).
- It reveals nothing about the library DB format, the audio path, or the Pro DJ Link implementation.
  Those were not touched by the root tooling. [?]
- "UI toolkit (JUCE?)": not stated in cdj3k-root. The only JUCE evidence is in the old GPL kernel
  patches (section 3) and cdj3k-emu's remark about "EP122's audio callback".

### Running or inspecting the firmware without hardware
- cdj3k-root itself: no. It needs a real deck (a USB stick plus a power cycle) and the AES key.
- The real enabler is nsaintot/cdj3k-emu (below). Its Developer Mode (`--dev`) opens a control API on
  TCP 4400+slot and a QEMU gdb stub on 1235+slot. It can run shell commands in the guest and follow
  its journal. Running `ps`, `lsof` and `ss` there is the zero-hardware way to answer "processes,
  binaries, library DB handling" for V2-099 and V2-100. [V from README; not run]

### Does it help cdj3k-emu's disk size or speed?
- Disk: not directly.
  - The 29.1 GB figure is `emmc::EMMC_SIZE`, a sparse qcow2 laid out like the real eMMC [V from
    cdj3k-emu docs/storage.md].
  - Partitions 1-7 total only about 0.7 GB: bootloader 4 MiB, trustfirmware 4, resource 4,
    recovery 128, firmware-a 256, firmware-b 256, settings 64.
  - Partition 8 "userdata" is about 28.4 GiB. It is `/mnt`, formatted ext4 by the guest on first boot,
    and holds the rekordbox cache. That one partition is the whole 29 GB.
  - cdj3k-root confirms `/mnt` on partition 8 holds only the overlay `pdj.tar.gz` plus a cache, so
    nothing needs 28 GiB at rest. [I]
- Speed: no.

---

## 2. TriMixxx (usr-ein/TriMixxx)

- Repo: https://github.com/usr-ein/TriMixxx (GPL-3.0, created 2026-06-01, last push 2026-10-28, 49
  stars). The author is Samuel Prevost. Site: trimixxx.e1n.sh.
- Fork of Mixxx: https://github.com/usr-ein/mixxx (2.5.6 base plus deck patches).
- Related: usr-ein/cdj2000-emulator, a fork of cdj2k-revival/cdj2000-emulator (see 2.5). Both Pro DJ
  Link work and the emulator are separate lines of interest for us.

### 2.1 Hardware [V from README]
- Compute: Raspberry Pi 4B (4 GB). A CM5 monolithic board was designed first and abandoned.
- Controller brain: LOLIN S3 Mini (ESP32-S3) on a custom `midi_s3_mini` PCB. It reads all controls
  and talks raw MIDI to the Pi over TTL UART at 115200 baud (`ttymidi` turns it into an ALSA MIDI
  device).
- Buttons and LEDs: "OneButton" daisy-chain rings.
  - Up to 50 CH32V003 nodes per ring, each with one button and 2x WS2812.
  - Cut-through UART frame protocol, positional addressing at boot.
  - Plus two button-and-LED satellite boards (play_cue_btn, loop_btn) with no MCU.
- Jog: a real CDJ-1000MK3 jog assembly, optical quadrature plus capacitive touch, decoded by the
  ESP32-S3 hardware pulse counter (PCNT). The DJTT article says 12,960 counts per turn, 210 mm
  platter. Tempo fader: 14-bit MIDI (CC 0x12 MSB, 0x32 LSB), read ratiometrically for a clean
  centre detent.
- Screen: 1024x600 touchscreen (the article says 10.1"). It is a purpose-built single-deck Mixxx skin
  with a big waveform.
- Audio: Behringer UCA222 USB (16-bit/48 kHz) in the article. The CM5 design had a PCM5242 I2S DAC.
- Case: 3D-printed, about CDJ-3000 footprint (low profile).
- Storage: DJ sticks automount read-only via udev/systemd (`dj-usb`), so pulling a stick mid-set
  cannot corrupt it.
- Bonus: hold PLAY at boot launches DOOM through `/dev/uinput`.

### 2.2 Software [V]
- Mixxx 2.5.6 fork with deck patches: downbeat colouring, Rekordbox beat-grid phase kept via the
  intro cue, and a `[Rekordbox], refresh` control for sticks mounted mid-set.
- Mixxx reads Rekordbox USB sticks (PDB, ANLZ), so no laptop is needed.
- Pi system: `performance` CPU governor (ondemand was the measured cause of xruns while scratching),
  systemd units, RAUC OTA config dir (`pi_config/rauc`), QEMU-based Pi image builds (`pi-qemu/`) with
  deploy scripts, and a golden snapshot flow.
- Two static Go daemons:
  - `trimixxx-launchd`: boot-mode launch manager; SysEx to and from the OS, because Mixxx scripts
    have no file, process or network access.
  - `trimixxx-deckkeys`: MIDI to uinput.
- Lesson: Mixxx's script engine only talks MIDI, so everything else goes through a SysEx-fed sidecar.

### 2.3 Jog and display handling [V/I]
- The jog is a pure MIDI interface: Note 0x42 for touch/scratch plus relative CC 0x11 ticks. Mixxx
  scratches when touched and pitch-bends otherwise. There is no motor and no jog LCD. The
  platter-feel work is Mixxx's scratch engine plus the 12,960 counts per turn encoder.
- The display is a Mixxx QML/XML skin on a small touchscreen. There is no custom compositor. No jog
  display (the 3000's jog LCD) is attempted. [I from README]

### 2.4 Does it speak Pro DJ Link? Yes, in a Python PoC, not yet in Mixxx [V]
- The README and STATUS.md (2026-07-30) are more precise than the DJTT article, which says it "acts
  as a player".
- `prolinks-compat/` is a Python PoC plus a spec (`docs/PROTOCOL.md`, `docs/FINDINGS.md`, Kaitai
  `ksy/prolink_djl.ksy` validated on 7,833 packets from 38 captures). It is GPLv2-or-later on
  purpose, so it can be upstreamed to Mixxx.
- Consume (pass-through, sends nothing on the DJL ports): discovers players, fetches a deck's
  `export.pdb` over NFS (byte-identical to the file on the ejected stick), lists 692 tracks. The
  decks serve their media over NFS (portmapper 111, mountd, nfsd 2049, export `/C/`), which agrees
  with `rpcbind` and `libtirpc` appearing in the 2020 CDJ-3000 GPL package list.
- Serve: a real CDJ-2000NXS sees the Pi on its LINK screen and can browse (11 categories, search,
  12 sorts, harmonic key matching), load and play MP3/AAC/WAV/AIFF, with artwork, hot cues, preview
  and main waveforms. One browse session was 568 requests with zero errors.
  - Verified only on the NXS (the DJTT article also says tested only on NXS).
  - Library served is the legacy `export.pdb` / DeviceSQL family, not Device Library Plus or
    OneLibrary. [I]
  - Phase B (port to Mixxx C++): a passive listener, `ProLinkDevice`, `ProLinkDiscovery`, sidebar
    feature; it transmits nothing on DJL ports. Kaitai cannot generate C++ writers, so serializers
    are hand-written.
- Open items in their own STATUS.md: the "opaque prefix word", a few undecoded message types
  (0x3b03, 0x3903, 0x3001, 0x3401), green key indicator.

### 2.5 CDJ-2000NXS emulator (a V2-101 lead) [V from README]
- cdj2k-revival/cdj2000-emulator (GPL-2.0, last push 2026-10-30) runs the CDJ-2000 / NXS stock
  firmware on a QEMU SH-4 board for MAIN plus a patched Blackfin BF531 simulator for the GUI.
  - Boots to the player screen in about 30 s; the TriMixxx fork reports 8 s on an M2 Pro.
  - It runs at real-time pace, so a TriMixxx-fork Pi emulated deck sees a real NXS's DJL timing
    (DHCP discovers at 1 s and 2 s, hello and claims, keep-alives every 2.0 s).
  - No jog, no audible audio. Dev tool, firmware not included.
- TriMixxx's `pi-qemu cdj up` wraps it and puts an emulated CDJ and an emulated TriMixxx deck on one
  virtual link. That is the same kind of bench V2-101 wants, for the older NXS generation.
- Takeaway for V2-101: two pieces of emulation-speed know-how are documented there: a 1 ms-tick
  fix on macOS (high-resolution timer) and a DSP-on-its-own-thread patch. Both are the sort of
  fix that matters if our TCG rig drops RTOS ticks.

### 2.6 Lessons for an own-CDJ product (V2-102)
1. Split compute from control: a small MCU (ESP32-S3) owns jog/encoders/LEDs and speaks plain MIDI.
   The Pi never sees a bounce, and the S3 can be reflashed alone.
2. Use a real CDJ jog assembly. Sourcing the jog was the hardest part; the author bought three
   CDJ-1000MK3s. Generic jogs have never found an audience. TriMixxx is not a product in that sense.
3. Read-only stick mounts avoid FAT32 corruption when a stick is pulled mid-set.
4. Real-world hiccup: an 18 s freeze loading a large AIFF from a slow stick, fixed in four days.
   Plan for slow USB sticks.
5. Scratching needs the `performance` governor; the `ondemand` governor caused xruns.
6. USB audio at 16/48 is a clear step down from a CDJ-3000X's DAC (the article says so). An own
   product needs a proper I2S DAC and clean power. The CM5 board had one (PCM5242); the shipped
   build dropped it.
7. A real-time DJ-link implementation needs a separate low-latency network thread. TriMixxx puts
   discovery on a dedicated network thread and keeps it passive until a deck needs it.
8. Library: they read Rekordbox sticks and serve legacy `export.pdb`. A 2026 product would also
   have to read and serve Device Library Plus / OneLibrary (SQLCipher DBs, see section 3). [I]
9. Licensing is not our call (user plus lawyer), but note: TriMixxx is GPL-3.0 with a GPLv2-or-later
   protocol library.
10. The effort signal: first working version took about 5 months (created 2026-06-01, article
    2026-10-16), with heavy AI-assisted workflow files visible in the repo. The hardware design
    was redone three times.

---

## 3. AlphaTheta / Pioneer GPL source distribution

Page: https://www.pioneerdj.com/en/support/open-source-code-distribution/gnu-open-source-license/
All file hosting is microCMS (`files.microcms-assets.io/assets/3b9e29ce734e49babfedb3f8d1e728e3/...`)
plus `alphatheta.com/product-large-files/...` for the newest models. The page does not print sizes
(except for XDJ-RX and XDJ-AERO). Sizes below came from HTTP HEAD requests.

### 3.1 What is published for the CDJ family

| Model | Listed version / date | Archive | Size | Status |
|---|---|---|---|---|
| CDJ-3000 | 1.50 / 2020-09-17 (Renesas era) | `CDJ-3000.tar.bz2` | 25,048,634 B (23.9 MiB) | Fetched, listed |
| CDJ-3000 | same | License.txt, Readme.txt | 2.27 MB, 1.2 KB | Fetched |
| CDJ-3000X | 1.40 / 2026-07-14 | `CDJ-3000X.tar.xz` (readme says `.tar.gz`) | unknown | Page link returns 404 (also for `.tar.gz`) |
| CDJ-3000X | same | License.txt (1.6 MB), readme.txt | | Fetched |
| CDJ-1500X | 1.01 / 2026-07-02 | `CDJ-1500X.tar.xz.00` to `.13` plus `sx-sdmax_CDJ-1500X.tar.xz` and `install_sdk.sh` | 13 x 241,172,652 B (about 230 MiB each) plus a 55,169,208 B last part plus 11,673,488 B | Not fetched: about 3.2 GB total |
| XDJ-AN | 1.10 / 2026-07-09 | similar split layout | | Not fetched |
| XDJ-AZ | 2.00 / 2026-10-15 | `XDJ-AZ.tar.gz` | | Link returns 404 |

Notes:
- Only the CDJ-3000 v1.50 archive was under the 300 MB limit and reachable. The CDJ-3000 tab lists
  only v1.50 and v1.40 of the 3000X; no CDJ-3000 for firmware 2.x or 3.x is published. The
  XDJ-RX/RX2/RX3/XZ/RR/AERO archives are older and mostly 200 MB parts; I did not fetch them.
- The licence texts for newer models mention things the 2020 archive does not.

### 3.2 CDJ-3000 v1.50 archive (`CDJ-3000.tar.bz2`, fetched and listed)
Location: `scratchpad\cdjsrc\cdj3000\CDJ-3000.tar.bz2`. Listing is `...\cdjsrc\list.txt` (12,581
entries). Only text recipe and patch files were extracted, into `...\cdjsrc\ex` (242 KB). Nothing
was built or run.

What it contains [V]:
- It is a Yocto BSP (poky 2.1.3, "krogoth"), not a kernel source tree and not a prebuilt image.
  There is no kernel tarball, so the sources are fetched by the recipes at build time. The readme
  says to build with `bitbake core-image-x11`, then an SDK, then `hfsprogs` and `mpg123` (two
  non-Yocto tarballs bundled in the archive: `hfsprogs.tar.bz2` 804 KB, `mpg123.tar.bz2` 915 KB),
  then the image again. Host: Ubuntu 16.04 64-bit.
- Top level: `poky` (5,357 meta entries), `meta-openembedded`, `meta-renesas`, `meta-linaro`,
  `meta-cdj3k` (Pioneer's own layer, about 300 files), `build/conf`.
- The Pioneer layer `meta-cdj3k` is the interesting part (the README in it is an unedited template,
  "meta-ep122").
- Machine: `salvator-x` on SoC `r8a7796` (Renesas R-Car M3-W). Config: `INITRAMFS_IMAGE =
  core-image-x11`, `INITRAMFS_IMAGE_BUNDLE = 1`, so the whole rootfs is a cpio embedded in the
  kernel `Image` (matches cdj3k-emu's g2m doc: a roughly 91 MB kernel with an embedded LZ4 cpio).

Component list (versions from recipes, license list and patch names) [V]:
- Kernel: `linux-renesas_4.9` (kernel 4.9, "4.9.0-yocto-standard"). Pioneer patch set (`CONFIG_PDJ`):
  - DT: `mod-dts.patch` rewrites `r8a7796-salvator-x.dts`: memory 0x48000000 (896 MB) plus 0x600000000
    (1 GB), so about 1.9 GB RAM. LVDS panel 1280x720, 198x111 mm, vesa-24. Ethernet PHY at address
    0x1d through an RTL8367 switch driver. Sound: `simple-audio-card` "DAC-DIT" with AK4490 (DAC) and
    AK4104 (S/PDIF out). An SD slot on sdhi0 (write-protect GPIO), eMMC on sdhi2 with
    `fixed-emmc-driver-type = <1>`. fan_control node. i2c1 and MSIOF/SPI for the "subucom".
  - `subucom_spi.c` (52 KB): the SPI driver for the sub-CPU (buttons, jog and so on). It matches
    cdj3k-emu's `subucom_virt`.
  - `ak4490.c`, `ak4104.patch`, `usb_gadget_uac2/hid/midi.patch`, `f_uac2.c`, `u_audio.c` (USB audio
    class 2 gadget, so the deck is a USB sound card on PC link), `add-hid-req.patch` (hidraw
    control requests), `rtl8367/` switch driver, `gpiodrv`, `fancont`, USB3 PHY firmware
    `r8a779x_usb3_v3.dlmem`, `udev_*.c` helper files placed in `fs/proc` for media hotplug
    (usb, sd, nfs, usbmtp, usbhid, usbg). These replace udev events.
  - `add-kernel-cmdline.patch` prepends `isolcpus=1 nohz_full=1 rcu_nocbs=1 irqaffinity=0,2-5` to the
    command line (CPU 1 is reserved for audio). `add-juce-alsa-trace.patch` /
    `CONFIG_OBSERVE_JUCE_ALSA=y`: traces when the JUCE ALSA thread's poll takes too long.
    This is the evidence that the audio thread uses JUCE's ALSA backend and the CPU 1 pinning
    (`alsa_cpu = 1`). `CONFIG_HZ=1000`, `NO_HZ_FULL`, CPU idle and freq off, CMA 24 MB.
  - `mmc-setting.patch`: the SDHI0 pin drive-strength and signalling fixups in the SD host
    (`ee100000.sd`).
  - Many drivers disabled in `cfg/fragment.cfg` (wireless, Bluetooth, most NIC vendors).
- Bootloader: `u-boot_2015.04`, a patched Renesas Salvator-X port (GPIO setup for mute, DAC chip
  select, panel backlight PWM, fan). Plus ARM Trusted Firmware (lpddr4 patch, secure boot disabled).
  Also `tools/Realtek/` (RTL8367 switch tool).
- Userland: BusyBox 1.24.1 (small patches), systemd 229, avahi (and `avahi-autoipd` with a
  `udhcpc.d/99avahi-autoipd` hook: link-local 169.254.x.x addressing for Pro DJ Link),
  openssh and dropbear are not both in the final image (the postprocess removes `sshd` units),
  alsa-lib/utils 1.1.0, `portaudio-v19`, `jack-utils`, pulseaudio, `mpg123` 1.25.12 (rebuilt and
  copied in as `libmpg123.so.0.44.10`), `libflac`, `libalac` (ALAC), `libsndfile`, libsamplerate,
  libvorbis, boost 1.67.0, gnutls 3.3.29, `hfsprogs`/`fsck.hfsplus` (HFS+ sticks), exfat-utils and
  fuse-exfat, e2fsprogs, dosfstools, `rpcbind` (NFS server side for media export), libjpeg-turbo.
  Xorg 1.18 with a custom `xf86-video-fbdev` (flip control for the rcar-du), matchbox window
  manager, `mini-x-session` setting `xrandr -s 1280x720`, a ppm boot logo. `bash` pinned to 3.2.48 to
  avoid GPLv3.
- Postprocess step: hostname `CDJ3K`, removes DirectFB, GTK, ICU, cairo, liberation fonts (final
  rootfs is trimmed, the sound theme files are removed).
- UI toolkit [?]: no Qt in the list. The player app is proprietary (`EP122`) and is not in the
  archive. JUCE (audio) is the only toolkit named, and only in kernel patches; whether the GUI is
  JUCE is not proven.
- Library DB [?]: `sqlite3_3.11.0` is a Poky recipe only; nothing library-specific in this old
  archive. See below for the newer models.

### 3.3 Newer models: what the licence texts and readmes say (archives not fetched)
- CDJ-3000X v1.40 (2026): build with `./build.sh all`. Ubuntu 18.04, `repo`, `qemu-user-static`,
  `device-tree-compiler`, `u-boot-tools`: a Rockchip SDK/Buildroot layout, not Yocto. Licence list
  includes: linux, uboot, alsa-*, avahi, bluez, busybox, cryptsetup, dbus, dropbear, jemalloc,
  libinput, libmali (Mali blob), mesa3d, mpg123, protobuf, rktoolkit, rkwifibt, **sqlcipher**,
  systemd, wpa_supplicant, X.Org, libdrm, Mbed TLS, BoringSSL, libFLAC, libmad.
- CDJ-1500X v1.01 (2026): licence list names exact versions: linux-4.19.206, uboot 2017.09,
  systemd 245.5, busybox 1.27.2, glibc 2.29, SQLite 3.32.3, SQLCipher 4.4.2, protobuf 3.12.4,
  libwebsockets 4.3.3, spdlog 1.13.0, fmt 10.2.1, jemalloc 5.3.0, mesa3d 20.3.4, libmali, openssl
  3.3.4, curl 8.14.1, mbedtls 3.6.3.1, monocypher 2.0.4, qrencode 3.4.2, xterm, X server
  1.20.4. RK3566 per cdj3k-emu.
- Inference [I]: SQLCipher in both newer lists is the only DB library that fits encrypted
  Device Library Plus / OneLibrary files (`exportLibrary.db`). This is not confirmed by a doc.
  Protobuf and libwebsockets are not explained anywhere I found. They could be Pro DJ Link v2 /
  remote control, cloud, or the "Link" features. [?]

### 3.4 What helps an emulator use a smaller disk, a real device tree, or a lighter boot?
- Smaller disk: indirectly. The v1.50 layer shows the Renesas deck ran its whole rootfs from an
  initramfs in the kernel Image and mounted the eMMC mainly for firmware slots, settings and
  `/mnt`. So the heavy userdata partition holds cache, not system. This supports shrinking
  partition 8. It does not give the layout of the RK3399 eMMC; cdj3k-emu already has that.
- Real device tree: the archive has the Renesas Salvator-X-based DTS patch (R-Car M3-W), which is
  the wrong SoC for the target (RK3399). Not useful for cdj3k-emu, which uses QEMU `virt` and a
  vanilla 6.6 kernel anyway. The 3000X v1.40 archive (RK3399 DTS, rk3399 kernel config, u-boot
  config) would give the real DTS and the kernel `.config`, but its link is dead as listed.
- Lighter boot: the v1.50 kernel patches suggest what the app depends on: `CONFIG_HZ=1000`,
  `isolcpus=1 nohz_full=1`, an ALSA period of 64 frames (cdj3k-emu: 64, 512 under TCG), and
  `NO_HZ_FULL` / `CPU_IDLE=n`. A TCG guest cannot meet these timings. cdj3k-emu already compensates
  (period 512 under TCG).

---

## 4. Findings for cdj3k-emu's two problems, and what to do

### 4.1 29 GB eMMC per player [V cause, I fix]
- Cause: `EMMC_SIZE = 29.1 GB`, partition 8 `userdata` = about 28.4 GiB, a sparse qcow2 that must
  pass a free-space check on the host ("29.1 GB free for each slot's eMMC image" in the README).
  The qcow2 file itself starts small.
- Fix path (not tested): make `EMMC_SIZE` configurable and shrink partition 8 to 1-4 GiB.
  - Partition 8 is formatted by the guest on first boot, so there is no cabinet content to keep.
  - Rekordbox/OneLibrary caches would live there, so keep several GB if the rig loads large
    libraries.
  - On Windows the NTFS sparse check is the real constraint (29.1 GB free per slot), so reduce the
    declared size, not just the qcow2.
  - Open question: do the Pioneer init scripts check the device size? Test with a 4 GiB partition.
- None of the three sources gives a ready-made smaller layout.

### 4.2 Slow x86 TCG [V cause, I options]
- Cause: aarch64 guest (RK3399 A72 userspace), software translation on x86, and an app tuned for
  `HZ=1000` / isolated-CPU audio. TCG is slow because every guest EL0 exception flushes the softmmu
  TLB when KPTI is on; cdj3k-emu already disables KASLR (which turns KPTI on for an A72).
- Options, best first:
  1. Run on an aarch64 host with a hypervisor: Windows 11 24H2 arm64 with WHPX (build 26100.3915+),
     Apple silicon HVF, or Linux aarch64 KVM. cdj3k-emu documents full-speed there. The Harvesta
     test laptops are x86 (X1 Carbon / Yoga) so this means a different machine.
  2. Reduce guest work under TCG: single deck slot, `snd_period=512` (already applied), lower the
     jog LCD refresh, and avoid the second instance.
  3. Port the NXS-emulator fixes (section 2.5): high-resolution tick timer, DSP/audio work on its
     own host thread, and a "fast core" for the display CPU. These are in cdj2k-revival and
     usr-ein forks (GPL-2.0), not in cdj3k-emu.
  4. For Pro DJ Link testing only, the old CDJ-2000NXS emulator (above) already runs real-time on
     x86 and Apple silicon with real DJL timing.
- None of the three sources improves TCG speed directly.

### 4.3 Using cdj3k-root's findings
- The `.UPD` format (LUKS1 ISO plus `XDJ-RR0.00` trailer plus CRC32) is already handled by
  cdj3k-emu's Install Firmware wizard, so there is nothing to add.
- The two partition IDs (mmcblk0p5 on Renesas, mmcblk1p8 on Rockchip) match the emulator layout.

---

## 5. What this means for V2-098 to V2-102

- V2-098 (Pro DJ Link bridge): TriMixxx's `prolinks-compat/docs/PROTOCOL.md` plus the Kaitai schema is
  the most complete open protocol write-up found. It is passive-first, GPLv2+. Deck media are
  exported over NFS plus a dbserver-style TCP query service; DJL discovery is UDP 50000 (keep-alive
  every 2.0 s, status every 0.2 s, claims). NXS-era only so far. CDJ-3000 differences are untested.
- V2-099 (CDJs as controllers): CDJ-3000 has USB device mode with UAC2 audio, MIDI and HID gadgets
  (`CONFIG_USB_CONFIGFS_F_UAC2/MIDI/HID`, hidraw control-request patch) in the 2020 firmware.
  Matches the "PC LINK" HID path. Confirm on the target firmware (3.x) using the emulator's
  Developer Mode.
- V2-100 (Crate writes and serves the CDJ library): the deck uses exFAT, FAT32, HFS+ sticks
  (`hfsprogs`, `fuse-exfat`). Newer firmware ships SQLCipher, presumably for Device Library Plus /
  OneLibrary [I]. The decks serve media over NFS (legacy DeviceSQL `export.pdb` proven). Whether the
  deck's DB is read by the app or only by link peers is still open.
- V2-101 (emulator rig): based on this research, the cheapest next steps are
  (a) shrink userdata and make it configurable; (b) test on an arm64/KVM host; (c) read the
  CDJ-3000X v1.40 GPL archive if the URL is repaired (ask AlphaTheta or use the page's link on the
  site rather than the scraped URL); (d) use `--dev` to list processes.
- V2-102 (own CDJ): see section 2.6. A realistic MVP is a Raspberry Pi 4 or CM5 with a real jog
  assembly and an ESP32-S3 controller; Pro DJ Link is the hard part.

## 6. What was not done, and open items
- Did not fetch: CDJ-1500X (about 3.2 GB), XDJ-AN, any other archive, the cdj3k-root release file,
  the firmware at `C:\Users\nosta\Downloads\harvesta-research\cdj3000` (untouched), or
  cdj3k-emu itself (docs read via the GitHub API only).
- CDJ-3000X and XDJ-AZ archive links on the AlphaTheta page return 404 from the URL the page
  fetcher gave. The right URL may be a redirect behind a browser click. Worth one manual try.
- No source says which UI toolkit the player app uses.
- Facts from the DJTT article that the repo does not confirm: "10.1-inch" screen (repo says 1024x600),
  "acts as a player" (repo: PoC and passive in Mixxx), and the Pi 4 audio card model.
- Scratch files: `C:\Users\nosta\AppData\Local\Temp\claude\dcef0d079ac3827f\e13b35e0-1478-467d-80f8-187535dee927\scratchpad\cdjsrc`
  (archive, listing, extracted recipes, licence texts) and `...\scratchpad\gh` (empty). Nothing in
  the Harvesta tree was changed except this report.
