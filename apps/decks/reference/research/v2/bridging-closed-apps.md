# Bridging closed apps into the core engine (audio + clock)

Date: 2026-11-13. Builds on `low-latency-sync-survey.md` (not repeated here).
Method: web search plus page fetches. Facts and ideas only; no source code copied; no reverse engineering of any commercial product is suggested.
Labels: **[P]** = confirmed on a primary source (vendor doc, official repo, spec). **[S]** = secondary source (press, forum, blog). **[INF]** = my reasoning. **[BG]** = background knowledge, not checked this session. **UNVERIFIED** = could not confirm. Rule used: anything not [P] is shown as such.
Latency rule: every millisecond figure below is either **[MEAS]** (measured or stated by someone, with source named) or **[INF]** (reasoning/arithmetic, never measured). No figure in this file was measured by us.
Validation: this file was checked on 2026-11-13 by an independent pass. Changes are marked **[V]** and listed in the last section, "Validation pass (2026-11-13)". Original wording of changed claims is kept in that table.

## Summary (10 lines)
1. Link Audio is real: it shipped in Live 12.4 on 2026-05-05 [P], it is in the open Link repo (`LinkAudio.hpp`) under GPLv2+ [P], and its public API lets any app publish and subscribe to channels [P, header]. Open-source third-party tools that send/receive to Live exist [S]; I could not test that Live accepts them. **[V]**
2. Its limits: 16-bit integer samples, interleaved, mono or stereo per channel stream [P]; local network only [P] (the transport protocol is not documented in anything I read; "UDP" was not confirmed **[V]**). Ableton publishes no latency figure [P]. The only number is one hobby blog on Wi-Fi: about 100 ms start, about 200 ms to stop dropouts [MEAS, single source, not wired] **[V]**. It is built for time-aligned recording, not tight live monitoring.
3. Recommendation for Live, same PC: a Rust bridge plugin (VST3/CLAP) on the master out, writing to shared memory, plus Link for tempo/phase. Link Audio is the zero-install fallback, accepted only where 100+ ms is fine.
4. Recommendation for DJ apps that cannot host plugins (Traktor, rekordbox, Serato; none of the three is documented to host VST, only secondary sources say no): write our own user-mode virtual ASIO driver. An ASIO driver is a COM DLL registered in the registry [S, SDK docs]; no source says it needs a kernel driver or Microsoft signing, but that is reasoning [INF], so no EV certificate and no Secure Boot problem is **expected, not proven**. FlexASIO is a working open example (MIT) [P]. **[V] Big caveat:** whether each DJ app accepts an arbitrary ASIO driver is still unverified, and there are signs of gating (rekordbox performance mode with non-Pioneer interfaces needs a paid plan above Core [S, older FAQ]; Serato performance mode needs supported hardware [S]). One user ran rekordbox 5.8 on Voicemeeter's virtual ASIO [S]. Test each app before committing.
5. That ASIO driver is clocked by the core, so the closed app runs on the core's clock: no drift on the same PC, about one buffer of added latency [INF].
6. Another laptop (case b): same virtual ASIO driver on the laptop, but it sends timestamped UDP packets over the wired switch; the core resamples to follow the laptop's free-running clock (NDI follows the sender's clock [P]; VBAN by design has no clock and leaves the receiver to follow [P, spec]). Expected extra latency 4-9 ms [INF, same as the budget table]; must be measured.
7. Sync: Live, Traktor, rekordbox, Serato and Maschine all have Link. Primary: Live [P], rekordbox [P], Serato DJ Pro 1.9.3+ [P], Maschine 2.5.6+ [P, corrected from 2.5.5], Traktor LE/PRO 2.11+ [P]. Traktor **Pro 4** is named only by launch press (July 2024) [S]. **[V]** Link licence is GPLv2+ or paid; rusty_link 0.4.9 is GPLv2+ and does not wrap Link Audio [P].
8. Beat alignment through a fixed-delay bridge: calibrate with a click and store a per-channel offset in the core; the core delays its own channels to match. Do not rely on apps reading latency from our driver (UNVERIFIED).
9. Rejected: loopback capture of DJ apps (WASAPI loopback cannot see ASIO audio [INF, no primary source; consistent with Microsoft's description that loopback copies the engine's output], exclusive streams cannot loop back [P]), writing a kernel audio driver (Windows 10 1607+ loads new kernel drivers only if signed via the Microsoft dashboard, which needs an EV certificate to open the account [P]), Dante/RAVENNA/AES67 (needs hardware or paid licences or PTP), ReaStream/JackTrip (wrong shape).
10. ReWire was discontinued by Reason Studios with Reason 11 (released 2019-09-25) and replaced by the Reason Rack Plugin [S]; Renoise dropped it in 3.5 [S]; Wikipedia still lists many hosts with ReWire, so "dead" is too strong **[V]**. The plugin-to-shared-memory pattern is the modern substitute [INF].
11. **[V] Validation result:** no correction reverses a recommendation. Three weaken one: (a) the virtual-ASIO plan for DJ apps is a hypothesis until each app is tested (gating); (b) "no signing needed" for a user-mode ASIO driver is reasoning only; (c) the Link Audio latency number is one Wi-Fi blog, not a wired measurement.

## Comparison table 1: ways to get a closed app's audio out (Q1)

| Method | Licence / cost | Driver install? | Typical latency | Clock drift handling | Main problems |
|---|---|---|---|---|---|
| Bridge plugin on Live master (own VST3/CLAP, shared memory) | Ours; VST3 SDK relicensed MIT in Oct 2025 (VST 3.8) [S] | No | About one host buffer plus our ring buffer [INF] | Need our own resampler if Live's device clock differs from core | Only works in hosts that load plugins; Live can. Traktor/rekordbox/Serato: no primary source says either way; secondary sources (competitor article, Pioneer and NI community posts, a Serato forum post) all say they do not host VST [S, UNVERIFIED] |
| Own virtual ASIO driver (user-mode DLL) | Ours; ASIO SDK dual-licensed: proprietary or GPLv3, announced 2025-10-15 [P, Steinberg press release]; FlexASIO is MIT (source only; ASIO SDK and trademark are separate Steinberg terms) [P] | Registry/COM install (ASIO key plus COM CLSID) [S, SDK docs]; no kernel driver and no signing needed is [INF], not proven | One buffer (e.g. 128-256 frames = 2.7-5.3 ms at 48k) [INF, arithmetic: frames / 48000] | Best: core clock drives the callback, no drift on same PC [INF] | Apps must accept an arbitrary ASIO driver (UNVERIFIED per app; gating signs for rekordbox and Serato [S]); multi-app testing; GPLv3 option makes the driver GPLv3, name/logo use must follow Steinberg guidelines (optional under GPLv3) [S] |
| VB-Cable | Donationware; may be distributed as-is with an app if the user can identify it and donate; the A+B and C+D variants cannot be bundled [P, VB licensing page] | Yes (signed by VB-Audio) | Windows engine path; no figure found | Windows resamples/clocks via engine; no explicit figure | Not for ASIO output; shared mode only; 96k max reported [S] |
| Voicemeeter / VBAN | Donationware; Potato cannot be bundled; VBAN-Spot needs a paid code [P]; VBAN protocol base (PCM audio, serial/MIDI) is free to use as-is, other codecs not included [P, VBAN spec] | Yes | VB says about 5 ms (256 frames) is the practical Windows floor via ASIO/KS; WDM path under about 30 ms [MEAS, VB forum statements, vendor claim] | VBAN has a 32-bit frame counter and explicitly no clock: sender is master, receiver follows [P, VBAN spec] | Crackling reports on Win11 [S] |
| VB Hi-Fi Cable and ASIO Bridge | Donationware [P] | Yes | No figure found | Not documented | Not verified in detail |
| ASIO Link Pro | Paid (about $40 for old v2.0) [S]; "abandonware", last v2.3 in 2015 [S] | Yes | "Adds no latency" claim; forum user saw one extra buffer in chains [S] | n/a | Win11 support UNVERIFIED |
| FlexASIO | MIT-style source licence [P] | Yes (ASIO driver DLL) | Default 20 ms buffer, configurable [P] | Depends on backend | Wraps a real Windows device; not a virtual endpoint |
| JACK2 on Windows (JackRouter ASIO bridge) | GPL-2.0 [P per survey] | Yes | No current figure found | Single graph clock | Old, fiddly; one report of host refusing JackRouter [S] |
| ASIO4ALL | Freeware, closed [BG] | Yes | Not verified | n/a | UNVERIFIED this session; it wraps hardware, does not loop apps |
| WASAPI loopback (whole endpoint) | Free, in Windows [P] | No | One engine period, about 10 ms default [BG, not checked; Microsoft doc gives no number]; shared mode only [P] | Windows engine | Cannot capture exclusive streams [P, Microsoft: only shared-mode streams can use loopback]; does not see ASIO output [INF; no primary source; one forum user reported ASIO inputs not working with it [S]] |
| WASAPI per-process loopback | Free; Windows 10 build 20348 or later [P] | No | Not documented; assume engine period [INF] | Windows engine | Captures or excludes "render streams" of a process tree [P]; same ASIO blind spot [INF]; sample app reportedly records silence for Teams [S, not re-checked]; doc wording conflict on include/exclude mode [S, not re-checked] |
| Microsoft SYSVAD sample (own kernel driver) | MS sample; a Virtual Audio Driver project builds on it [S] | Yes, kernel | Depends | Depends | Windows 10 1607+ loads new kernel drivers only if signed through the Microsoft dashboard; an EV certificate is needed to open the dashboard account [P]. Attestation signing suits test and client-only use; production release expects HLK test logs; attestation drivers are not published on Windows Update [P]. Older cross-signed drivers still load if Secure Boot is off [P]. "Test signing needs Secure Boot off" was not on any page I read [UNVERIFIED] |
| Scream (virtual network sound card) | MS-PL [P] | Yes, kernel (unsigned; test mode, Secure Boot off) [P] | Described as minimal; receivers buffer about 4 UDP payloads [P] | Not discussed [P] | Good design reference for "virtual card sends PCM over multicast" |
| Dante Virtual Soundcard / Via | Proprietary; DVS price quoted $79.99 transferable, $49.99 single machine (2023) [S], another listing $29.99 [S]. **[V]** Search snippets of Audinate's own pages say DVS transferable $79.99 and Dante Via $59.99 permanent with a 30-day trial; I could not open the Audinate pages (403/522), so still unverified at primary | Yes | Configurable; no figure found | PTP-style Dante clock; needs a clock leader (hardware or Via PC) [S, single listing, UNVERIFIED] | Price and licence mixed in sources; treat $29.99 as stale/wrong until seen on Audinate's store |
| RAVENNA / AES67 virtual soundcards | Free RAVENNA VSC (ALC NetworX, 8x16, Win 7-10) [S]; Lawo VSC paid [S]; DIGISYN 64x64 [S] | Yes | AES67 2 ms packet time baseline (survey) | PTPv2 | Win11 support of free VSC UNVERIFIED |
| NDI audio | Free tools; NDI SDK is royalty-free subject to its terms [P, NDI docs]; redistribution needs attribution links, DLLs in the app folder, no bundling of NDI tools, and contacting NDI before using "NDI" in a product name [P]; the EULA file inside the SDK was not read; the Advanced SDK is a separate paid offer [S] | Yes (NDI tools/ virtual drivers) | About 6 ms network [MEAS, NDI's own docs, vendor claim; not re-checked this pass] | Receiver resamples to follow the sender [P, not re-checked] | Not as tight as AES67/Dante, says NDI itself [P, not re-checked] |
| JackTrip | MIT for the project; GPL for the Classic GUI in unsigned GitHub builds; ASIO in some Windows builds is subject to Steinberg terms [P, repo LICENSE.md] | Needs JACK + ASIO | Depends on JACK period; extra queue optional (survey) | Buffer based | Windows setup pain reported [S] |
| SonoBus (app and plugin, AU/VST; VST3 not confirmed) | GPL-3.0 [P] | No (standalone/plugin) | User safety buffer; no figure [P] | Not described [P] | README says plugin AU and VST on macOS and Windows; VST3 not named, and the 1.7.2 release lists only app installers [P]. PCM 16/24/32 bit or Opus [P, not re-checked] |
| ReaStream (Cockos plugin) | Free (ReaPlugs) [S] | No | Anecdotal only: one user found NDI plugins less laggy [S] | Not documented | Plugin only; protocol not documented [UNVERIFIED] |
| Link Audio (Live 12.4+) | GPLv2+ in the Link repo [P] | No | See Q2. No figure from Ableton [P]; one Wi-Fi blog says 100-200 ms [MEAS, single source] | Aligned to Link beat timeline [P] | Only apps that implement it (Live, Push, Move, Note, third-party) |

## Comparison table 2: closed apps and clock sync (Q3)

| App | Link | Start/stop sync | MIDI clock | Notes |
|---|---|---|---|---|
| Ableton Live 12 | Yes, built in [P] | Yes (Link 3 start/stop, user action only) [P] | Live can send/receive MIDI sync [BG] | Link Audio since 12.4 [P] |
| Traktor | Yes, LINK button in Global Section; NI support article says "TRAKTOR LE / PRO 2.11 or higher" or version 3 [P]; it does not name Pro 4. Pro 4 launch press (July 2024) says Pro 4 has Link and MIDI clock [S]. **[V]** | NI support article does not address it; it only warns phase can drift after stopping and resuming [P] | Pro 4 has MIDI clock per launch press [S]; not seen in NI docs | Global Clock becomes the sync reference; BeatSync mode recommended; wired switch recommended by NI [P] |
| rekordbox | Yes: LINK button in global section, deck BEAT SYNC turns into LINK [P]; the FAQ does not say since which version **[V]** | Yes: linked apps and hardware can be started or stopped together [P, rekordbox FAQ] **[V]** | UNVERIFIED | Cannot change Link BPM from the deck tempo slider; not available with DVS REL/ABS or beyond +-100% tempo range [P]; third-party tools exist that read rekordbox memory to output Link (not recommended, reverse-engineering) |
| Serato DJ Pro | Yes, 1.9.3 and above [P, Serato release notes] | UNVERIFIED: Serato's 1.9.3 notes describe BPM/tempo only **[V]** | UNVERIFIED | Sync button becomes LINK; first Link peer sets tempo [S via search; Serato support page returned 403] |
| Maschine | Yes since **2.5.6** [P, NI support article; the earlier "2.5.5" came from press] **[V]**; 3.5.0 notes list latest Link incl. Start/Stop [S]; Maschine+ Link over USB since 3.3.1 [S] | Yes in 3.5.0 [S] | [BG] | Some users hit start/stop preference confusion [S] |
| Common synth apps | Not generally; plugins follow the host tempo (VST3 process context) [BG] | via host | via host | Standalone synths: UNVERIFIED, check each one |

## Q1: audio capture on Windows

**Same PC, plugin route.** A bridge plugin on Live's master is the simplest path for Live. Ideas from prior art: WDM2VST had Send/Receive plugins with named Windows shared memory and a lock-free ring buffer plus adaptive jitter control, but it also ships a kernel driver and was archived on 2026-05-23 [S, GitHub README]. VoidLinkAudio ships VST3 send/receive plugins for any DAW over Link Audio, GPL-2.0-or-later [S]. Reuse the pattern, not the code.

**Why not loopback.** Microsoft documents loopback as capturing the audio engine's mix, shared mode only; exclusive streams cannot be looped back [P, re-read 2026-11-13: "Exclusive-mode streams cannot operate in loopback mode"]. ASIO bypasses the Windows audio engine, so an app on ASIO produces nothing for loopback to copy [INF]. **[V] Correction of wording:** the earlier "supported by vendor statements" is not borne out; I found no vendor or Microsoft page that says it. The only related evidence is one forum user who could not get ASIO inputs to work with loopback [S]. Per-process loopback (Windows 10 build 20348+) selects or excludes the "render streams" of a process tree [P]; the ASIO blind spot is [INF]. I found no source that tests per-process loopback against an ASIO app; **test it before ruling it out**.

**Own driver.** Two very different things:
- *Kernel audio driver* (SYSVAD style): **[V]** Microsoft's signing policy: from Windows 10 1607, new kernel-mode drivers must be signed through the Microsoft dashboard, and an EV certificate is needed to create that account [P]. Attestation signing is described as the route for testing on client-only systems; production drivers are expected to submit HLK logs; attestation-signed drivers are not published on Windows Update [P]. Cross-signed drivers still load if Secure Boot is off [P]. "Test signing needs Secure Boot off or suspended" was in the first draft as [P] but is not on the pages I re-read: **UNVERIFIED**. Microsoft's own audio sample list names only SYSVAD [P, not re-read]; I did not find a newer Microsoft virtual audio sample (UNVERIFIED that none exists). For a private personal tool this is heavy and fragile. Avoid.
- *User-mode ASIO driver*: ASIO drivers are COM DLLs loaded by the host app, registered under `HKLM\SOFTWARE\ASIO` with a CLSID that points to a COM `InprocServer32` entry [S: cwASIO SDK docs, community forums; no Steinberg spec page found]. **No source I read says such a DLL needs no Microsoft signing or no kernel driver; that stays [INF].** FlexASIO is a working open example (MIT for the source; ASIO SDK and trademark are separate Steinberg terms) [P]. Steinberg announced a GPLv3 option for ASIO on 2025-10-15 [P, Steinberg press release]. Older forum threads (to July 2025) said ASIO and GPLv3 were incompatible; that was the old proprietary-only licence [S]. A GPLv3 driver is fine for a private GPL project [INF]. This is the strongest candidate for DJ apps. Whether Traktor, rekordbox and Serato accept an arbitrary ASIO driver (rather than certified hardware only) is **UNVERIFIED**; hints: rekordbox 5.8 worked with Voicemeeter's virtual ASIO [S]; rekordbox 7 performance mode with non-Pioneer interfaces needs a plan above Core [S, older FAQ]; Serato performance mode needs supported hardware [S].

**Network audio stacks.** NDI: about 6 ms transport [MEAS, NDI docs, vendor claim], receiver resamples to follow the sender clock, no PTP [P]. AES67/Dante/RAVENNA: PTP, hardware or paid software, see survey. SonoBus: GPL-3.0, PCM or Opus, wired is lowest latency [P]. VBAN: UDP-based, no clock and no sync process; sender is master, receiver follows [P, VBAN spec]; the spec is free to use as-is for PCM audio and serial/MIDI [P]. ReaStream: Cockos plugin, anecdotal [S]. JackTrip: MIT project licence [P]; needs JACK; on Windows ASIO is needed for low latency and setup is hard [S].

## Q2: Ableton Link Audio (verified)

- **What it is.** An extension of Link so peers can announce named audio channels and exchange audio aligned to the shared musical timeline [P: Link README and ableton.github.io/link]. Live 12.4 adds it: audio from other devices appears as a Live input; Live and Push 3 Standalone send and receive; Move and Note send only [P: Ableton blog and release notes].
- **Released?** Yes. Live 12.4 released 2026-05-05 as a free update for Live 12 owners; 12.4.1 on 2026-05-28 fixed recorded-audio alignment with latency-adding effects [P: Ableton Live 12 release notes]. The blog page I read still said "public beta"; the later release notes override it. **[V]** The same Ableton release notes list 12.4.16 on 2026-10-30 as the latest [P] (12.4.15 on 2026-10-28 had a Windows Defender-related install/launch error, fixed in 12.4.16 [P]). 12.4.3 (2026-07-14) made Sync to Incoming Audio ignored when Link Audio is off and fixed a crash with certain Link Audio peers [P]. Whether Link Audio is in every Live 12 edition (Intro, Standard, Suite) was not settled: one trade article says the update is free for all Live 12 owners [S]; the edition grid text was not readable. Your installed 12.4 therefore has it.
- **Open?** Yes, in the open Link repo: `include/ableton/LinkAudio.hpp` and `link_audio/` [P]. Header licence: GPL v2 or later; proprietary use needs a deal with Ableton [P]. The LICENSE.md I read does not name Link Audio separately [P]. No separate wire-protocol document found; the third-party "link-wire-spec" mentioned in the earlier survey was not read for audio and is UNVERIFIED.
- **API shape [P, header].** `LinkAudioSink` (publishes a named channel; only transmits when someone subscribes; real-time-safe commit), `LinkAudioSource` (subscribes by channel ID; receives buffers on a Link thread with beat time, tempo, session ID, sample rate, frame count). The Link README says: if the app uses Link Audio anywhere, include `LinkAudio.hpp` instead of `Link.hpp` in every compilation unit [P; **[V]** wording corrected, it comes from the README, not the header]. The repo also ships a `examples/linkaudio` example with ASIO, WASAPI, CoreAudio, JACK and PortAudio backends [P, file listing]; I did not confirm that it sends and receives. The header file is copyright 2025 Ableton and marked GPLv2+ [P].
- **Formats [P, header].** 16-bit signed integer samples, interleaved; 1 or 2 channels per channel stream (mono/stereo); sample rate given per buffer; receiver must adapt rate and buffer size [P]. No float, no more than stereo per stream. No latency figure in the header.
- **Latency.** Ableton: buffer size affects it, use low buffers on receivers and high on senders; Live has a Latency slider, a "Sync to Incoming Audio" switch and a peers list showing buffered amount [P]. Both Link and Link Audio must be on for all participants; the receiving track must be armed with monitoring In; a wired LAN is recommended and Wi-Fi is supported but depends on the network [P, release notes]. Ableton gives **no latency number** anywhere I looked (release notes, README, ableton.github.io, header) [P]. Only one Live peer should monitor [S]. A hands-on blog on Wi-Fi started at about 100 ms, saw dropouts, needed about 200 ms and called live playing difficult [MEAS by that blogger, single source, Wi-Fi, not wired]. No wired-LAN measurements found. **So treat 100 ms+ as a planning guess [INF from that one measurement], not a fact, until measured on a wired switch.**
- **Third party receive from Live?** Yes in practice. VoidLinkAudio (GPL-2.0-or-later, statically links Link) ships receive/send for Max, Pd, TouchDesigner, VCV Rack, openFrameworks, with Windows x64 builds; it says Link Audio is an alpha API and that Pd needs 48 kHz to avoid ring-buffer overflow when Live runs at 48k [S]. CDM says it also works between apps on one machine [S]. I did not find a Rust implementation; `rusty_link` 0.4.9 (2026-04-02) does not mention Link Audio [P].
- **Verdict.** Real, released, open (GPLv2+), receivable by our core. It is a good "no-install" bridge for Live where latency can be 100+ ms and quantized launches are used. It is not the low-latency answer.

## Q3: sync

- **Link.** Header-only C++17 library; MSVC 2022 on Windows; on Windows the README recommends an ASIO driver for audio-clock timestamps; apps should add output latency to the system time they give Link so devices with different latencies line up at the outputs; Ableton's own tests allow 3 ms alignment and require it to hold when output latency changes [P]. Licence GPLv2+ or proprietary [P].
- **Rust.** `rusty_link` 0.4.9: GPL-2.0-or-later, wraps the abl_link C wrapper, includes a Rust port of the host-time filter, builds on Windows 11 with CMake 3.14+, no Link Audio [P]. For Link Audio we would need our own FFI or C++ shim to `LinkAudio.hpp` [INF].
- **Start/stop.** Shared only on user action; apps start per their own quantum and phase [P].
- **MIDI clock.** 24 pulses per quarter note, tempo only plus song-position pointer, no phase correction [BG]. Windows needs a virtual MIDI port tool; Windows MIDI Services loopback status UNVERIFIED. Use only where an app lacks Link.
- **Latency compensation through a bridge [INF].** Link phase says "this beat is heard at host time T + app's output latency". If our bridge adds a fixed delay B, the closed app's sound reaches the core late by B relative to Link peers. Two fixes: (1) core adds the same B to its own channels (or to everything except the external channel) so all line up; (2) the virtual ASIO driver reports B inside its reported output latency so the app compensates by itself. Fix (2) depends on each app feeding driver-reported latency into Link, UNVERIFIED. Fix (1) is app-independent and needs a one-time click calibration. Choose (1).

## Q4: prior art

- **ReWire.** Co-developed by Propellerhead and Steinberg, launched 1998 with ReBirth; up to 256 audio tracks, 4,080 MIDI channels, shared transport and timing; host/device model [S: Wikipedia]. **[V]** Reason Studios dropped it with Reason 11: announced about 2019-08-26 and released 2019-09-25; the Reason Rack Plugin was offered instead, and users were told to keep an older Reason for ReWire projects [S: KVR thread, Mix Online, Reason Studios help]. Renoise dropped it in 3.5 (forum post dated 2025-07-07) [S]. Wikipedia still lists many hosts and says it is used on Windows and macOS, so it is discontinued at its main device vendor, not removed everywhere [S]. Some hosts dropped it too (Cubase 12 forum reports, not re-checked) [S]. No formal general successor [S]. Lesson (reasoning [INF]): it was a driver-free, sample-accurate, in-process protocol that faded because plugin formats took over and 64-bit/OS changes made it costly to keep.
- **ReaRoute.** Optional Windows ASIO driver in Reaper, 16 channels in and out; Reaper must be the master app and, by default, releases the audio driver when not focused [S]. Lesson: a virtual ASIO driver that targets one host is a long-standing, accepted pattern.
- **BlackHole (macOS).** GPL-3.0, 2 to 256 channels, 32-bit float, claims zero added latency; needs drift correction on aggregate devices; does not need kernel extensions [P: README]. Lesson: free-running clocks drift; tell the user which device is the clock master. No Windows build [P]. Loopback (Rogue Amoeba) not researched [UNVERIFIED].
- **Scream.** Virtual card that multicasts PCM with a 5-byte header; receivers buffer about four packets [P]. Lesson: tiny header (rate, width, channels, mask) is enough for LAN PCM.
- **NDI.** Receiver resamples to follow sender clock [P]. Lesson for case (b).
- **Send/receive plugins.** "Senderella" and "Wormhole" found nothing. Real ones: WDM2VST (archived), ConnectDAWs (VST3, internet, high latency by author's own words), VoidLinkAudio, DawAudioStreamer (to OBS/Discord) [S].
- **Bitwig.** Per-plugin process isolation (survey). It does not bridge to other DAWs; no public bridge protocol found [UNVERIFIED].

## Q5: recommendation

### Live, case (a) same PC
1. Run Link: core joins the session as tempo master; Live follows.
2. Put our Rust bridge plugin on Live's master (and optionally on chosen tracks for stems). It copies audio into a shared-memory ring buffer (lock-free, named mapping) tagged with Link host time and sample position; core reads it as a mixer channel.
3. The core resamples with a small adaptive ratio if Live's device clock differs from the core's. Best case: Live uses our virtual ASIO driver (below), so the clock is the core's and no resampling is needed.
4. Fallback: Link Audio for quick, no-code receive where 100+ ms is acceptable.

### DJ apps, case (a)
Own virtual ASIO driver, one instance loaded by each app, each mapped to one core channel, callback driven by the core's period event. **[V] Step zero:** before writing it, check on the gig apps themselves that each one lets you pick a third-party ASIO driver and still plays in its full performance mode (rekordbox and Serato may gate this by plan or hardware [S]). A free way to test: install Voicemeeter (donationware, its virtual ASIO is a stand-in) and select it in each app. Fall back to VB-Cable/Voicemeeter (WASAPI shared) if an app refuses it; that route costs a few ms more and adds Windows resampling [INF].

### Live and DJ apps, case (b) another wired laptop
Same ASIO driver on the laptop, but the driver packs PCM into UDP packets with a sequence number and sender timestamp, sent unicast to the core over the switch. The core runs a jitter buffer and an adaptive resampler locked to packet arrival rate. Link runs over the same switch for tempo/phase (NI recommends a wired switch for Link [P]). For Live-only, Link Audio over the switch is the zero-install option, same 100+ ms caveat.

### Latency budget (reasoning, not measured; **[INF] throughout**)

| Path | App buffer | Bridge hop | Core buffer/jitter | Extra vs. direct | Total end to end (app to speaker) |
|---|---|---|---|---|---|
| (a) Live + shared-memory plugin | Live ASIO 128-256 f = 2.7-5.3 ms | about 0 (memory copy) | 1-2 core periods = 2.7-5.3 ms | 3-5 ms | about 10-16 ms incl. output device buffer |
| (a) DJ app + own ASIO driver | 128-256 f = 2.7-5.3 ms | about 0 | 1 period 2.7 ms | about 3 ms | about 8-13 ms |
| (a) DJ app + VB-Cable shared mode | engine period about 10 ms [BG] | about 0 | 2.7-5 ms | 10-15 ms | about 20-30 ms |
| (b) any app + ASIO-over-UDP | 2.7-5.3 ms | 0.5-1 ms wire + packetising 1-2.7 ms | 2-5 ms jitter + resampler | 4-9 ms | about 12-22 ms |
| (b)/(a) Live via Link Audio | Live buffer + Latency slider | network | Link Audio buffering | 100-200+ ms [MEAS: one Wi-Fi blog; the 110-220 total is [INF] arithmetic on it] | about 110-220 ms [INF] |

Existing numeric anchors (all [MEAS] by a vendor or third party, none by us): NDI about 6 ms transport (NDI docs, vendor claim); VB-Audio 5 ms practical Windows floor (VB forum statements, vendor claim); AES67 2 ms packet time (survey, spec default); Link Audio 100-200 ms (one Wi-Fi blog); FlexASIO default 20 ms buffer (FlexASIO README, a default setting not a measurement). Everything in the table above is arithmetic or reasoning. A DJ cueing/phasing by ear tolerates a constant offset but not jitter; the constant is calibrated out, so jitter and glitches matter more than the absolute figure.

### What must be measured
1. Loopback click test: app click out, record at core output, to get true latency per path (average and 99th percentile), at 48k with 128/256/512 frames.
2. Clock drift ppm between the laptop and the core PC over 30+ minutes; verify the resampler keeps the buffer level stable without clicks.
3. Link phase error between Live, Traktor and the core on the wired switch, before and after the fixed bridge offset.
4. Link Audio latency on a wired gigabit switch and on localhost, with the Live Latency slider at its minimum that still gives no dropouts.
5. Whether Traktor, rekordbox, Serato and Live accept a custom ASIO driver, and how they treat its reported latency.
6. Whether per-process loopback sees any audio from an app on ASIO (expected: no).
7. CPU/priority behaviour when two apps and the core all use MMCSS threads; Windows power and DPC latency.

## What I could not verify
(Original list, written before the validation pass. See the last section for which items were settled and which remain open.)
- Traktor Pro 4 specifically supporting Link (NI support page says "Traktor"; older press says 2.11+/Pro 3).
- Start/stop sync and MIDI clock for Traktor, rekordbox, Serato, and standalone synth apps.
- Whether Traktor/rekordbox/Serato host plug-ins (one competitor article says no for rekordbox and Serato DJ Lite).
- Whether those DJ apps accept a non-certified virtual ASIO driver (Serato and rekordbox may need compatible hardware or a licence mode).
- Link Audio wire protocol document; Link Audio latency on wired LAN; Link Audio on localhost (only CDM says it works); Live's channel/stream limits; the Live Link Audio FAQ and manual pages returned 403/404 here.
- Live 12.4.16 release (press only).
- Per-process loopback with ASIO apps; its latency.
- VB-Cable, Voicemeeter, ASIO Link Pro Win11 behaviour with ASIO output; VBAN spec text (PDF unreadable); ASIO4ALL details.
- Dante Via price; DVS price conflict ($29.99 vs $49.99/$79.99); DVS clock-leader requirement from a single listing.
- JackTrip licence; NDI SDK licence; SonoBus VST3; ReaStream protocol; RAVENNA VSC on Windows 11; Loopback (Rogue Amoeba).
- A newer Microsoft virtual audio sample beyond SYSVAD.
- Windows MIDI Services loopback as a MIDI-clock path.
- GPL/ASIO-SDK compatibility details beyond Steinberg's statement as reported by press.

## Sources (accessed 2026-11-13)
- https://github.com/Ableton/link (README: licence, Link Audio, latency compensation) [P]
- https://ableton.github.io/link/ (Link Audio concept, 3 ms tests, start/stop) [P]
- https://raw.githubusercontent.com/Ableton/link/master/include/ableton/LinkAudio.hpp (API, 16-bit, mono/stereo, GPLv2+) [P]
- https://raw.githubusercontent.com/Ableton/link/master/LICENSE.md [P]
- https://www.ableton.com/en/release-notes/live-12/ (12.4 on 2026-05-05, 12.4.1) [P]
- https://www.ableton.com/en/blog/live-12-4-is-coming (device roles; page still said beta) [P]
- https://cdm.link/ableton-live-12-4-adds-link-audio-updated-effects-hands-on-details/ [S]
- https://www.pushpatterns.com/blog/ableton-live-link-audio-guide (100-281 ms notes) [S]
- https://www.production-expert.com/production-expert-1/ableton-live-124-released-link-audio-updated-devices-and-move-and-note-20 [S]
- https://github.com/gluon/Void-LinkAudio ; https://forum.ableton.com/viewtopic.php?t=253365 [S]
- https://docs.rs/crate/rusty_link/latest [P]
- https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording [P]
- https://learn.microsoft.com/windows/win32/api/audioclientactivationparams/ne-audioclientactivationparams-process_loopback_mode [P, via search]
- https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-attestation [P]
- https://learn.microsoft.com/en-us/windows-hardware/drivers/samples/audio-driver-samples [P]
- https://learn.microsoft.com/en-us/samples/microsoft/windows-driver-samples/sysvad-virtual-audio-device-driver-sample/ [P, via search]
- https://github.com/duncanthrax/scream [P]
- https://github.com/dechamps/FlexASIO and /blob/master/LICENSE.txt [P]
- https://heise.de/-10963451 ; https://librearts.org/2025/11/steinberg-relicenses-vst3-and-asio/ ; https://cdm.link/open-steinberg-vst3-and-asio/ (ASIO/VST3 relicensing) [S]
- https://vb-audio.com/Services/licensing.htm ; https://shop.vb-audio.com/en/content/3-Terms-of-use [P]
- https://forum.vb-audio.com/viewtopic.php?p=7595 ; https://voicemeeter.com/?p=235265 (5 ms floor) [S]
- https://www.getdante.com/releases/dante-virtual-soundcard/windows/dante-virtual-soundcard-v4-5-0-5-windows ; https://www.mixonline.com/technology/news-products/audinate-announces-transferable-dvs-license ; Thomann DVS listing [S]
- https://docs.ndi.video/all/using-ndi/ndi-for-audio/technical-facts-about-ndi-for-audio.md [P]
- https://www.ravenna-network.com/wp-content/uploads/2023/01/RAVENNA-AV_AES67_ST2110.pdf ; https://www.digisynthetic.com/?p=3684 [S]
- https://github.com/essej/sonobus [P] ; https://github.com/jacktrip/jacktrip [P, licence not stated] ; https://support.jacktrip.com/troubleshooting-windows-drivers-and-asio [S]
- https://jackaudio.org/faq/jack_on_windows.html [P]
- https://www.cockos.com/wiki/index.php/ReaRoute ; https://reaper.blog/2022/01/rearoute-reastream-tutorial [S]
- https://github.com/GeekASMR/wdm2vst ; https://github.com/JosefLeinweber/ConnectDAWs-VSTPlugin [S]
- https://github.com/ExistentialAudio/BlackHole [P]
- https://en.wikipedia.org/wiki/ReWire_(software_protocol) ; https://help.reasonstudios.com/hc/en-us/sections/360000648153-ReWire-discontinued [S]
- https://support.native-instruments.com/support/solutions/articles/69000879473-how-to-sync-traktor-to-other-applications-via-ableton-link [P]
- https://rekordbox.com/en/support/faq/ableton-link [P]
- https://serato.com/dj/pro/expansions/more/abletonlink [P, via search]
- https://www.musicradar.com/news/tech/now-nis-maschine-supports-ableton-link-645870 ; https://community.native-instruments.com/discussion/40 (Maschine 3.5.0) [S]
- https://learn.microsoft.com/windows/win32/api/audioclient/nn-audioclient-iaudioclient3 ; https://github.com/juce-framework/JUCE/issues/560 (2.67 ms shared-mode period example) [P/S]

## Validation pass (2026-11-13)

Checker: independent pass, no assumption that the report was right. Method: official pages fetched where reachable. Blocked or unreadable (HTTP 403/522/429 or unreadable PDF text): Serato support pages, Audinate store/FAQ pages, Native Instruments product page, Steinberg developer page, Ableton Link Audio FAQ. Verdict words: confirmed / corrected / still unverified / wrong. Nothing was found wrong outright. Source tags: [P] primary, [S] secondary.

Score: 50 claims checked. Confirmed 26, corrected 8, wrong 0, still unverified 16.

| # | Claim (original wording or short form) | Verdict | Source URL | Note |
|---|---|---|---|---|
| 1 | "Link Audio ... shipped in Live 12.4 on 2026-05-05 [P]" | confirmed | https://www.ableton.com/en/release-notes/live-12/ | Release notes: 12.4 on May 5, 2026. Both Link and Link Audio must be on for all participants. |
| 2 | "12.4.1 on 2026-05-28 fixed recorded-audio alignment with latency-adding effects" | confirmed | same | Also 12.4.3 (2026-07-14): Sync to Incoming Audio ignored when Link Audio is off; crash fix. |
| 3 | "12.4.16 on 2026-10-30 [S, UNVERIFIED]" | confirmed | same | Upgraded to [P]. 12.4.16 is the latest listed; it fixes a Windows Defender-related install/launch error in 12.4.15. |
| 4 | "In the open Link repo: include/ableton/LinkAudio.hpp" | confirmed | https://github.com/Ableton/link | README: use LinkAudio.hpp instead of Link.hpp if Link Audio is used anywhere. |
| 5 | "GPLv2+ or proprietary; LICENSE.md does not name Link Audio" | confirmed | https://raw.githubusercontent.com/Ableton/link/master/LICENSE.md ; https://raw.githubusercontent.com/Ableton/link/master/include/ableton/LinkAudio.hpp | Header is copyright 2025 Ableton, GPLv2 or later. Proprietary use: contact Ableton. |
| 6 | "16-bit signed integer, interleaved, mono or stereo per channel" | confirmed | LinkAudio.hpp (above) | int16 samples; 1 or 2 channels per commit. Header has no float and no latency text. |
| 7 | "No latency figure in the header" | confirmed | LinkAudio.hpp; https://ableton.github.io/link/ ; release notes | Also none in README, project page or release notes. Ableton gives no number. |
| 8 | "Third parties can send and receive streams [S]" | confirmed | https://ableton.github.io/link/ ; LinkAudio.hpp | The public API has a sink (publish named channel) and a source (subscribe). That is [P]. That Live accepts a third-party peer is shown only by VoidLinkAudio [S]; I did not test it. |
| 9 | "Move and Note send only" | confirmed | https://www.bonedo.de/?p=2771660 (via search) | Secondary only; Ableton blog not re-read. |
| 10 | "UDP-style LAN only [P]" | corrected | https://ableton.github.io/link/ | Docs say local network. "UDP" is not stated in anything I read. Now: LAN [P], transport protocol UNVERIFIED. |
| 11 | "Latency 100-200+ ms [S]" | corrected | https://www.pushpatterns.com/blog/ableton-live-link-audio-guide | It is one blogger's measurement on Wi-Fi, not Ableton's figure and not wired. Relabelled [MEAS, single source]. Planning guess only. |
| 12 | "The header advises not to use plain Link and LinkAudio side by side" | corrected | https://github.com/Ableton/link | The advice is in the README: include LinkAudio.hpp instead of Link.hpp in every compilation unit. |
| 13 | "Traktor has Link (2.11+ or Pro 3)" | confirmed | https://support.native-instruments.com/support/solutions/articles/69000879473-how-to-sync-traktor-to-other-applications-via-ableton-link ; .../69000879484-how-to-sync-traktor-and-maschine-using-ableton-link | NI: "TRAKTOR LE / PRO 2.11 or higher" or 3. Wired switch recommended. |
| 14 | "Traktor Pro 4 supports Link" (wording UNVERIFIED) | still unverified | https://sonicstate.com/amped/2024/07/18/ni-introduces-traktor-pro-4/ | Launch press says Pro 4 has Link and MIDI clock [S]. NI support pages do not name Pro 4. A test on the real Pro 4 install settles it (LINK button in Global Section). |
| 15 | "rekordbox has Link; start/stop UNVERIFIED" | confirmed | https://rekordbox.com/en/support/faq/ableton-link | Link yes. Start/stop together: yes (upgraded from unverified). Restrictions as in the report. |
| 16 | rekordbox Link since which version | still unverified | same | The FAQ does not say. rekordbox v6.8.x notes (late 2023 to March 2024) do not mention Link. |
| 17 | "Serato DJ Pro Link since 1.9.3" | confirmed | https://serato.com/dj/pro/downloads/1.9.3/releasenotes | Release notes name Link in 1.9.3. |
| 18 | Serato Link start/stop | still unverified | same | Release notes describe BPM sync only. Serato support pages returned 403. |
| 19 | Traktor Link start/stop | still unverified | NI support article (row 13) | Article does not address it; only says phase can drift after stop and resume. |
| 20 | MIDI clock for Traktor, rekordbox, Serato | still unverified | https://sonicstate.com/amped/2024/07/18/ni-introduces-traktor-pro-4/ | Only Traktor Pro 4 MIDI clock appears, in press [S]. Nothing for the other two. |
| 21 | "Maschine Link since 2.5.5 [S]" | corrected | https://support.native-instruments.com/support/solutions/articles/69000879484-how-to-sync-traktor-and-maschine-using-ableton-link | NI says MASCHINE 2.5.6 or later [P]. Press had 2.5.5. 3.5.0 start/stop remains [S]. |
| 22 | Traktor, rekordbox, Serato DJ Pro do not host VST | still unverified | https://community.native-instruments.com/discussion/7124/3rd-party-vst-support ; https://forum.djtechtools.com/t/running-plugins-in-traktor/50567 | Every source says no, but all are forum or competitor posts. No vendor page states it. Serato Studio (different product) does host VST3. A vendor spec page or a test settles it. |
| 23 | DJ apps accept a non-certified virtual ASIO driver | still unverified | https://forum.vb-audio.com/viewtopic.php?p=3795 | One user ran rekordbox 5.8 on Voicemeeter's virtual ASIO [S]. rekordbox 7 performance mode with non-Pioneer interfaces needs a plan above Core (older FAQ) [S]. Serato performance mode needs supported hardware [S]. Nothing found for Traktor. Test each app with Voicemeeter's ASIO. |
| 24 | "An ASIO driver is a COM DLL" ([BG]) | confirmed | https://learn.microsoft.com/windows/win32/com/clsid-key-hklm ; cwASIO SDK docs (via search) | Registered under HKLM\SOFTWARE\ASIO with a CLSID pointing to a COM InprocServer32 DLL. Source is SDK docs and community, not a Steinberg spec page. |
| 25 | "User-mode ASIO driver needs no kernel driver and no special signing" | still unverified | https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later- | No page says it. Microsoft's policy covers kernel-mode drivers and PnP driver packages; an ASIO DLL is neither. That is reasoning. Settle by building a trivial ASIO DLL, installing on a clean Windows 11 PC (Secure Boot on, Defender/Smart App Control on) and loading it in a host. |
| 26 | "ASIO SDK has a GPLv3 option since Oct 2025 [S]" | confirmed | https://ocl-steinberg-live.steinberg.net/_storage/asset/808575/storage/master/Press%20Release%20-%202025-10-15%20-%20OBS%20Partnership-%20EN.pdf | Upgraded to [P]. Steinberg press release dated 2025-10-15: dual licence, proprietary plus GPLv3. Old forum posts (to July 2025) saying ASIO is GPL-incompatible refer to the old terms. Licence text itself and ASIO usage guidelines not read (SDK zip not downloaded). |
| 27 | "FlexASIO is MIT-style [P]" | confirmed | https://raw.githubusercontent.com/dechamps/FlexASIO/master/LICENSE.txt | MIT for the source. ASIO SDK and trademark are separate Steinberg terms. |
| 28 | "VST3 now open source (Steinberg, Oct 2025) [S]" | confirmed | https://www.soundonsound.com/news/steinberg-adopt-mit-license-vst3 | Secondary: MIT licence with VST 3.8 (Steinberg press release dated 2025-10-29 seen in a listing, text not read). |
| 29 | "WASAPI loopback: shared mode only; exclusive cannot loop back" | confirmed | https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording | Microsoft: exclusive-mode streams cannot operate in loopback mode. Loopback copies the engine's output stream. |
| 30 | "ASIO blind spot ... supported by vendor statements in S" | corrected | same | I found no vendor or Microsoft statement. Only one forum user report [S]. Attribution removed; claim now shown as [INF]. |
| 31 | "Per-process loopback: Windows 10 build 20348 or later" | confirmed | https://learn.microsoft.com/windows/win32/api/audioclientactivationparams/ne-audioclientactivationparams-process_loopback_mode | Minimum Windows 10 build 20348. Modes include or exclude "render streams" of a process tree. |
| 32 | Loopback (incl. per-process) cannot capture audio sent through ASIO or exclusive mode | still unverified | (none) | Exclusive part is [P] (row 29). ASIO part has no primary source. No test of per-process loopback against an ASIO app found. Settle with item 6 of "What must be measured" (play a click through ASIO, capture loopback, check silence). |
| 33 | "Kernel audio driver needs EV certificate + Partner Center" | confirmed | https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later- ; https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-reqs | Windows 10 1607+ loads new kernel drivers only if signed via the dashboard; EV certificate needed to establish the account. |
| 34 | "A shipping build needs attestation signing with an EV cert [P]" | corrected | https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-attestation | Attestation is for testing on client-only systems; production drivers are expected to submit HLK test logs; attestation drivers are not published on Windows Update. Cross-signed drivers still load with Secure Boot off. Still true: for a private tool, an EV certificate is needed and a kernel driver is the heavy path. |
| 35 | "Test signing needs Secure Boot off [P]" | still unverified | (none found on pages read) | The policy page I read only says cross-signed drivers load if Secure Boot is off. Test-signing page not read. |
| 36 | "No newer Microsoft virtual audio sample than SYSVAD" | still unverified | https://learn.microsoft.com/en-us/windows-hardware/drivers/samples/audio-driver-samples | Not re-read this pass. |
| 37 | Dante Virtual Soundcard and Dante Via prices | still unverified | https://www.audinate.com/dante-via ; https://my.audinate.com/node/4954 | Audinate pages blocked (403/522). Search snippets of those pages: DVS transferable $79.99; Via $59.99 permanent, 30-day trial. 2023 press: single-machine $49.99. The $29.99 listing looks stale. Open the Audinate store to settle. |
| 38 | "DVS needs a Dante clock leader (hardware or Via PC)" | still unverified | (none) | Single listing in the original; not found on a primary page. |
| 39 | "JackTrip licence not confirmed" | confirmed | https://raw.githubusercontent.com/jacktrip/jacktrip/main/LICENSE.md | MIT for the project; GPL for the Classic GUI in unsigned GitHub builds; signed builds without it are MIT; ASIO in some Windows builds is under Steinberg terms. |
| 40 | "SonoBus GPL-3.0 [P]" | confirmed | https://github.com/essej/sonobus | GPLv3 (some dependencies more permissive). |
| 41 | "SonoBus plugin: VST3 not confirmed" | still unverified | https://github.com/essej/sonobus ; https://api.github.com/repos/essej/sonobus/releases/latest | README says AU and VST on macOS and Windows. VST3 not named. Release 1.7.2 lists app installers only. |
| 42 | "VB-Cable donationware, may be bundled with credit; Voicemeeter donationware (Potato paid)" | confirmed | https://vb-audio.com/Services/licensing.htm | VB-Cable/Voicemeeter Standard/Banana may be distributed as-is if users can identify and donate; Potato and A+B/C+D cannot be bundled; professional use needs licences. |
| 43 | VBAN: "frame counter only, no clock sync [BG]; spec unreadable" | confirmed | https://vb-audio.com/Voicemeeter/VBANProtocol_Specifications.pdf | Read the PDF text: 32-bit frame counter; "no clock and no synchronization process", sender is master and receiver follows; the base protocol (PCM audio, serial/MIDI) is free to use as-is; other codecs are not part of the licence. |
| 44 | "NDI SDK licence UNVERIFIED" | confirmed | https://docs.ndi.video/docs/sdk/licensing | Royalty-free subject to terms; redistribution needs attribution links and the registered mark, DLLs in the app folder, no bundling of NDI tools, contact NDI before using NDI in a product name. The EULA file inside the SDK was not read. Advanced SDK is separate. |
| 45 | "rusty_link 0.4.9 (2026-04-02), GPL-2.0-or-later, no Link Audio" | confirmed | https://docs.rs/crate/rusty_link/latest | Also lists Win 11 with WASAPI as tested. |
| 46 | "ReWire is dead" | corrected | https://en.wikipedia.org/wiki/ReWire_(software_protocol) | Discontinued by Reason Studios with Reason 11 (released 2019-09-25). Renoise dropped it in 3.5. Wikipedia still lists many hosts and says it is used on Windows and macOS. So: discontinued at its main device vendor, not gone everywhere. |
| 47 | "ReWire: Propellerhead + Steinberg, 1998, ReBirth; Reason Rack Plugin is the replacement" | confirmed | same ; https://www.mixonline.com/technology/product-of-the-week-reason-11 | Reason 11 announced about 2019-08-26 (KVR thread), released 2019-09-25. Rack Plugin offered instead; users told to keep an older Reason for old ReWire projects [S]. |
| 48 | Link Audio wire protocol document; wired-LAN latency; localhost use; stream limits | still unverified | https://ableton.github.io/link/ | Docs name no wire protocol, no latency, no limits. Settle by reading the Link Audio implementation or by running Live and a Link Audio peer on a wired switch and on localhost. |
| 49 | Summary "extra latency 3-10 ms [INF]" for case (b) | corrected | (internal) | Budget table says 4-9 ms. Both are [INF]; summary now says 4-9 ms. |
| 50 | Is Link Audio in every Live 12 edition (Intro, Standard, Suite) | still unverified | https://www.ableton.com/en/live/compare-editions/ | New gap. One trade article says the 12.4 update is free for all Live 12 owners [S]; the edition grid was not readable. Check the compare-editions page by eye. |

### Latency numbers, who measured what
- Measured by someone else (vendor claim or single source): Link Audio 100-200 ms (one Wi-Fi blog); NDI about 6 ms (NDI docs); VB-Audio 5 ms floor (VB forum); AES67 2 ms (spec default); FlexASIO 20 ms (a default setting).
- Reasoning only (arithmetic or guesses): every figure in the latency budget table; the 2.7-5.3 ms buffer figures (frames / 48000); "about 10 ms" Windows shared-mode period [BG, not checked]; all "extra vs direct" columns; the 4-9 ms for case (b).
- Measured by us: none.

### Changes to recommendations
1. DJ apps (Traktor, rekordbox, Serato): "own virtual ASIO driver" stays the lead idea but is now a hypothesis. It needs a first test: does each app accept a third-party ASIO driver and keep full performance mode? rekordbox and Serato show gating signs.
2. "No kernel driver, so no EV certificate or Secure Boot problem" is reasoning, not a finding. Test on a clean Windows 11 PC.
3. Link Audio fallback: the "100+ ms" figure is one Wi-Fi measurement. Keep it as a planning guess and measure on wired LAN.
4. Nothing else changed. The Live plan (shared-memory plugin plus Link) and the loopback rejection stand; the loopback rejection rests on inference for the ASIO case.

### Still unverified, and what would settle it
- Traktor Pro 4 Link in NI docs; Traktor and Serato start/stop; MIDI clock for Traktor, rekordbox, Serato: open each app's settings on the real install.
- rekordbox Link since which version: rekordbox version history pages.
- VST hosting in the three DJ apps: vendor manual or release notes; or load a test plugin.
- Third-party ASIO driver acceptance in DJ apps: test with Voicemeeter virtual ASIO in each app.
- No-signing user-mode ASIO DLL: clean-PC install test.
- Loopback vs ASIO audio, including per-process loopback: a click test.
- Test signing and Secure Boot; newer Microsoft virtual audio sample: Microsoft docs not read.
- Dante prices and clock-leader rule: Audinate store and manual.
- SonoBus VST3: install list or build files.
- Link Audio wire protocol, wired and localhost latency, limits, edition coverage: Ableton compare-editions page, Link Audio headers, a wired test.
- Not re-checked this pass (left as in the original): Live and Push 3 send/receive wording, Link README 3 ms test claims, Scream details, NDI resampling statement, Bitwig, ReaStream, ASIO4ALL, ASIO Link Pro on Win11, RAVENNA VSC on Win11, Rogue Amoeba Loopback, Windows MIDI Services loopback, Cubase ReWire reports.

### Added sources (accessed 2026-11-13)
- https://ocl-steinberg-live.steinberg.net/_storage/asset/808575/storage/master/Press%20Release%20-%202025-10-15%20-%20OBS%20Partnership-%20EN.pdf [P]
- https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later- [P]
- https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-reqs [P]
- https://support.native-instruments.com/support/solutions/articles/69000879484-how-to-sync-traktor-and-maschine-using-ableton-link [P]
- https://serato.com/dj/pro/downloads/1.9.3/releasenotes [P]
- https://vb-audio.com/Voicemeeter/VBANProtocol_Specifications.pdf [P]
- https://docs.ndi.video/docs/sdk/licensing [P]
- https://raw.githubusercontent.com/jacktrip/jacktrip/main/LICENSE.md [P]
- https://forums.steinberg.net/t/asio-license-and-open-source-software/696630 [S]
- https://sonicstate.com/amped/2024/07/18/ni-introduces-traktor-pro-4/ [S]
