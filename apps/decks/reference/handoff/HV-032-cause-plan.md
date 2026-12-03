# HV-032: finding the cause of the DB2 stalls (dev plan, 6 Nov 2026)

For Reqs and the user. Nothing in sections 2 and 4 has been run on the laptop yet. Section 1 was read-only.

## 1. What is known now (read-only checks on the laptop, desk research)

- **The driver is Ploytec's, not Thesycon's.** Allen & Heath ship it, built by Ploytec GmbH ("usb-audio.de"):
  - xone_db2.sys, XONEDB2W.sys and XONEDB2M.sys, all version 2.9.91.0, dated 7 Feb 2018.
  - Nothing newer was found. allen-heath.com refused our fetcher, so the official downloads page itself is unchecked.
- **The DB2's USB firmware reports revision 2.00** (REV_0200 in Windows' hardware id). We found no list of DB2 USB firmware versions. On the DB4, A&H have shipped USB-interface firmware updates (1.3.9 → 1.4.1, changing the transfer type) and, for one user, a special build through support. **Asking A&H support for the current DB2 USB firmware is the cheapest next step.**
- **The DB2 is not a standard USB audio device.** Its only interface is vendor class FF, plus a MIDI interface. An open-source reverse-engineering project (github.com/mischa85/snd-xonedb4) describes the DB2/DB4/DX family as a Ploytec vendor protocol over bulk and interrupt transfers, not isochronous USB Audio Class.
- **Known reports:**
  - The Allen & Heath forum thread "Xone:DB2 Windows 11 Traktor" (posts from Feb 2025 to Jan 2026) describes our fault: playback stops, and a DB2 power cycle resumes it. A&H have not answered.
  - The DB4 on Windows 11 is called unstable with the official driver.
  - The DB4 on AMD gives blue screens in Xone_db4.sys; A&H passed that to Ploytec.
- **Laptop:**
  - **CPU:** i7-1260P (fast and slow cores).
  - **USB:** the DB2 is directly on the Intel PCH xHCI controller (8086:51ED), root port 9, with no hub. The two X1s sit behind a VIA hub.
  - **Power plan:** "DJ USB audio" (custom). USB selective suspend is off. PCIe link state power management is on *Maximum power savings* (AC and DC). The Windows power mode overlay is *Balanced* on AC.

## 2. (a) USB trace across a stall: Windows' own ETW, nothing installed

`tools/usbtrace.ps1` (new, not run yet) records Windows' own USB 3 trace providers into a circular file:
- Microsoft-Windows-USB-USBXHCI, Microsoft-Windows-USB-UCX and Microsoft-Windows-USB-USBHUB3 are all present on the laptop.
- It uses logman and tracerpt, which come with Windows.
- `watch` stops the trace 15 s after Harvesta logs a stall, so the file holds the minutes before the stall and the stall itself.

What the trace answers, for the DB2's endpoints at the stall:

| Seen in the trace at the stall | Points to |
| --- | --- |
| Transfers keep being submitted and complete with data, but the ASIO callbacks stop | The driver's ASIO layer (user-mode DLL or its thread): **driver** |
| The driver stops submitting transfers (nothing new on the DB2's endpoints) | **Driver** (kernel part stuck) |
| Transfers are submitted but never complete, or end in errors (timeout, stall, transaction error), or the port resets | **DB2 hardware/firmware**, the cable, or the laptop's USB controller/power |

Steps (each one needs the user's OK in the dev chat):
1. **Pilot (done, 6 Nov 10:59, v0.4.0, Balanced, during a 4-minute soak):**
   - **Size:** 35 MB a minute, about 109,000 events, none lost. So the 1 GB circular file holds the last 29 minutes.
   - **Cost:** none measurable. The callback average was 0.53 ms during the trace and 0.54 ms in the 2 minutes after it, and the slowest callback was 2.5 ms and 2.7 ms. The period is 10.7 ms. There were no gaps.
   - **The DB2 can be told apart:**
     - It is the device 0A4A:FFD2 on the PCH controller, port 9.
     - It has one isochronous endpoint (0x02), two bulk OUT endpoints (0x04, 0x05) and two bulk IN endpoints (0x83, 0x86).
     - Nearly all of the transfer traffic in the trace is the DB2's: one kind of transfer 200 times a second, cycling through 9 requests in flight, and another 42 times a second. Both came at a steady rate every second (199–201 and 41–43).
     - At a stall, the trace will show whether these keep coming, stop or fail.
   - **Seen by chance: a silent open at the start.**
     - When Harvesta started, the DB2's stream opened 4 times without a callback.
     - v0.4.0 then restarted the DB2 after 10 s, and the sound came back 16 s after the start. v0.4.1 restarts it after 3 s.
     - After that the 4 minutes played with no dropout.
     - The trace was not running at that point.
2. **Run:** start the circular trace (1 GB) first, then the Harvesta soak, then `watch`.
   - A silent open is kept as its own file, `usb-open-N.etl`, and the trace starts again.
   - The first stall in mid-set ends the watch, 25 s after the stall, so the file covers the stall, the DB2 reset and the reopen.
   - Then `report` makes the CSV, and I read it on the mini PC.

The trace can change timing a little. Run it as its own diagnostic soak, not as an acceptance soak.

3. **Result: one stall caught (soak of 6 Nov from 11:43, v0.4.0, Balanced).**
   - **Setup:** firmware 1.0.2. Driver preset 5 ms × 4 with DefBufferSize 512 forced; on 1.0.2 only the 512 takes effect. The 1 GB circular trace held 3.68 million events, none lost.
   - **When:** at 13:23:54.81, 100 minutes in, the last transfer came in from the DB2. Harvesta logged "no callback for 413 ms" at 13:23:55.
     - Up to then the callbacks were regular: none late, the slowest 4–6 ms against a 10.7 ms period.
     - The stall came 0.8 s after the soak's minute-100 change (deck A stopped and loaded its next track, and decks C and D stopped).
     - The 10 earlier mid-set stalls fell at many different points of the 4-minute cycle (1, 1, 21, 51, 83, 91, 93, 152, 192 and 223 s after a change), so there is no clear link to loading.
   - **What the trace shows on the DB2's endpoints:**
     - **The isochronous keep-alive (0x02) kept its schedule.** It ran at 20 transfers per 100 ms, every 100 ms from 3 s before the stall until Windows restarted the DB2 21 s later.
       - The driver never stopped sending it, so its wake-ups never stopped either.
       - It is isochronous OUT, which completes on schedule even if the device takes nothing. So it says nothing about the DB2 itself (the research chat's correction).
     - **The PCM IN stream on EP 0x86 (DB2 to laptop) stopped.**
       - It used 128 KiB transfers with flags 1, which the research chat confirms only the PCM reader posts. The MIDI IN pipe on 0x83, with flags 3, sat idle with requests waiting all along.
       - One transfer had completed every 42.67 ms. After 13:23:54.81, none completed.
       - The driver still had all 7 of its requests waiting, and none ended in an error. They waited 21 s, until the restart cancelled them (status CANCELED).
     - **The bulk OUT stream (laptop to DB2) kept completing without errors**, but at 7–8 a second. That is about 40 % of the 18.75 a second that real time needs, so the DB2 had stopped taking audio in both directions.
     - **No failed or cancelled transfers before the stall.** There was also no port reset or hub event. There was no USBHUB3 event 196 that day: the last ones were on 5 Nov 00:34–00:57, while the laptop sat idle.
     - **Harvesta's 4 reopens (13:24:00–13:24:13) changed nothing on the USB side.** The driver kept its requests in flight across close and open. Only the device restart (13:24:15.6) cleared it. From 13:24:16.5 the DB2 streamed again on new pipes, before Harvesta reopened at 13:24:23.
   - **What it points to:** the DB2's USB board stopped streaming PCM: nothing came in on 0x86, and audio going out was taken at well under real time. By the table above, that is "submitted but never complete": the **DB2 firmware**.
     - The keep-alive and power management are ruled out as the trigger.
     - The driver is not the cause, but it adds to the harm. It recovers only on an error or a halt, and has no timer, so it never notices the stall or reports it. A reopen cannot clear it.
     - For our own driver (HV-036), the deadline goes on IN completions, because OUT kept completing for 21 s.
   - **What follows:**
     - Firmware 1.2.0 (HV-035) replaces exactly this path: the PCM moves to interrupt endpoints.
     - Until then, v0.4.1's reset after 1 s without a reopen first (HV-023) is the right recovery. Here v0.4.0 was silent for 28 s; with v0.4.1 it would have been about 10–11 s (1 s wait, 7 s restart, 2–3 s reopen).
     - An own driver (HV-036) could reset just the stuck IN pipe instead of the whole device.
   - **Files:**
     - Trace: `runs\usbtrace-soak-20261106\usb-stall-132355.etl` on the laptop.
     - Mini PC: the trace, its CSV and the analysis scripts (`stall_usb.py`, `urb_window.py`, `stall_phase.py`) in the session scratchpad.

4. **The cable-pull drill on 1.0.2 (6 Nov, 14:06 and 14:08, the soak playing, v0.4.0, traced):**

   | | Pull 1 | Pull 2 |
   | --- | --- | --- |
   | Last good PCM IN (0x86), disconnect on port 9 | 14:06:29.369 | 14:08:14.468 / .493 |
   | Cable back (port connect) | 14:06:34.312 (out **4.9 s**, not 2 s) | 14:08:48.826 (out **34.3 s**) |
   | Reset done, enumerated, started | 34.492, 34.656, 34.894 | 48.983, 49.205, 49.408 |
   | Driver's stream start, iso 0x02 restarts | 35.391, 35.402 | 49.879, 49.890 |
   | First PCM IN completion | 35.436: **1.12 s after connect** | 49.925: **1.10 s after connect** |
   | Harvesta's first callback | about 35.5–36.0: the 5 s wait had ended at 34.4, and the reopen took 0.6 s | about 53.5: the driver asked for a reset at 49, then the reopen came after Harvesta's backoff |
   | Silence in all | about 6.8 s | about 39.4 s |
   | Harvesta's own share, after the DB2 was streaming | 0.1–0.6 s | **about 4 s** |

   - **At the disconnect:**
     - Every waiting request ended within 7 ms: one with a transaction error (0xC0000011) and the rest CANCELED (0xC0010000). None ended with "device not connected".
     - The isochronous 0x02 stopped with the rest, and restarted 11 ms before the first PCM IN on the new device.
     - The hub's requests to the old device failed (0xC000000E) twice: at once, and about 0.3 s later. Each pull had a new device handle after the re-arrival.
     - Nothing in the trace suggests the old stack lingered behind open handles. Not proved, though: the trace has no PnP removal events.
   - **Endpoints:** the PCM IN on 1.0.2 is 0x86 and the PCM OUT is 0x05. UCX's endpoint list agrees with the transfer flags on this trace.
   - **For HV-038:**
     - **The DB2 side is fixed at about 1.1 s,** from connect to first audio. The 2 s target is won or lost in Harvesta.
     - **Pull 2 lost about 4 s** to the phantom 44.1 kHz opens and to the reopen backoff after the driver's reset request.
     - **The pnputil attempt** came while the cable was out, and failed with 1167.

5. **A stall on firmware 1.2.0 (soak of 6 Nov from 14:54, v0.4.0 built 5 Nov 20:15, Balanced, traced, `-FwVer`):**
   - **The stall:**
     - It came at 16:39:40, 1 h 45 min in, after 589,233 callbacks. The driver reported no error.
     - The 1.2.0 firmware therefore does not end the stalls.
   - **The last transfers:**
     - The last completed OUT (0x05) was at 40.149974 and the last IN (0x86) at 40.150843, under 1 ms apart. Both directions stopped together.
     - Before that, the DB2's controller raised no interrupt at all for 85 ms (40.061 to 40.146). Then 4 OUT and 4 IN completed in a 5 ms burst, all of full length (OUT 12,288 B = 24 × 512 B, IN 15,360 B) and all successful.
     - The driver resubmitted all 8 at once, and none of them ever completed.
     - No other device was busy on that controller then, so the trace cannot tell whether the DB2 or the controller paused for those 85 ms.
   - **The 5 s before the stall:**
     - There was no control traffic to the DB2 and no completion with a non-zero status.
     - There was no short OUT transfer, so this was not a host underrun.
   - **After the stall:**
     - 4 requests stayed pending on each audio pipe, and 4 on the 9-byte IN pipe (EP 3).
     - At 41.605 the driver stopped all three endpoints (xHCI Stop Endpoint), and the requests ended CANCELED.
     - The control transfers that followed, decoded from the setup packets, came in two rounds:
       - **Round 1:** fwver's 'V' (8 B) at 41.667. Then the driver's own restart: SET_CUR rate on 0x86, 0x05 and 0x86; GET_CUR on 0x86; 'I' read; 'I' write 0x32 (41.668–41.752). Then CLEAR_FEATURE(ENDPOINT_HALT) on 0x86 and 0x05 at 42.042 and 42.043 (URB 0x1E, reset pipe), and fresh submissions at 42.04.
       - **Round 2:** the pipes were stopped again (canceled at 42.26) for fwver's 'I' read at 42.323. The same restart followed (42.324–42.408), then CLEAR_FEATURE(HALT) on 0x86 and 0x05 at 42.657 and 42.658, and submissions at 42.66.
     - **Every one of these requests completed with status 0.** The device accepted the whole restart twice, but **none of the submissions ever completed.**
     - So replaying the rate SET_CURs, the 'I' write 0x32 and the halt clears has already been tried, by the driver itself, and it does not clear this hang. Not replayed: SET_CONFIGURATION, and SET_INTERFACE alt 1, which is sent only after the device starts.
   - **Why the driver acted:** the abort and resubmit came about 0.6 s after db2-fwver started, at 40.99 (most of that 0.6 s is PowerShell's compile). So it is most likely the stock driver suspending and resuming streaming around the fwver request. This proves that abort, reset pipe and resubmit do not bring this hang back. The control endpoint answered throughout (firmware 1.2.0 (k3)).
   - **Harvesta's 4 reopens (16:39:46–58)** caused no USB traffic at all on the DB2's pipes: an ASIO reopen never reaches the device.
   - **Recovery:**
     - Windows' restart at 16:39:58 took 6.4 s. The new pipes streamed again from 16:40:00, and the sound was back at 16:40:07, 21.8 s after the stall.
     - The installed build predates HV-023's reset after 1 s. With it, the silence would have been about 7–10 s.
   - **The soak report (14:54–17:54, 180 min; v0.4.0 built 5 Nov, traced):**
     - The run itself finished: 101 loads, 0 failed, exit code 0, no crash.
     - **Dropouts: FAIL.** There was the one stall, plus 1 interval over 2 periods, which is the 87.5 ms before the stall.
     - Over 1.5 periods: 5,212. This is reported only, not judged on a traced run.
     - Headroom and memory are not judged either. This is a traced run, and the build predates HV-013, so it doesn't log `tracks_mb`; private memory grew 790 → 1,195 MB. CPU was flat (7.0 % → 7.3 %).
   - **The slowest callback of the soak ran 86.9 ms, at 16:39:40,** inside the 85 ms pause. The next slowest was 12.0 ms, at 16:30:34.
     - The audio thread was frozen mid-callback, as well as the USB interrupt handling on CPU 0. A pause that holds both points at the whole machine (an SMI, say) or a long high-priority hold on the audio thread's core, rather than a single slow USB DPC.
     - A kernel trace would tell these apart.
   - **The host gap (checks for Reqs, 6 Nov evening):**
     - The 85 ms before the stall is the only gap over 5.1 ms between DB2 completions in the 42.7 min the trace covers (15:56:54–16:40:07).
     - Harvesta's log agrees: in 6,286 s before the stall, every second's longest callback interval was under 20 ms, except 87.5 ms at 16:39:40.
     - **The 1.0.2 stall at 13:23 had no host gap.** The trace covers the whole soak, and the longest gap between DB2 completions in it was 6.6 ms. The USB controller never paused over 5.2 ms in the 10 s before, and IN came every 42.7 ms up to its last at 13:23:54.81.
     - So there are two triggers. Since v0.4.1, every callback gap over 30 ms is logged ("callback_gap").
   - **No reopen reaches the DB2, on either firmware:**
     - On 1.0.2 at 13:23, Harvesta's 4 reopens (13:24:00–13:24:13) caused no control transfer and no new request on the DB2. The first EP0 or hub traffic after the stall was Windows' restart at 13:24:15.7.
     - The driver kept OUT 0x05 (about 8 a second) and the iso keep-alive going the whole time.
     - So the start handshake is sent only when the device starts. The reopens never tested whether replaying it would clear the hang.
   - **OUT during the 1.0.2 stall:**
     - Before it, OUT 0x05 completed every 53.335 ms (2,560 frames at 48 kHz).
     - During the 21 s, it completed every 128.09 ms (127.7–128.4, steady, n = 162). That is not 133.3 ms (19.2 kHz).
     - It matches a round 128 ms (1,024 microframes, or 2,560 frames at 20.0 kHz) plus about 0.09 ms. A fixed overhead points at a firmware loop paced by a timeout, rather than a clock at the wrong rate.
   - **The DB2's start sequence** is the same on 1.0.2 (drill, 14:06:34.78) and on 1.2.0 (after the restart, 16:39:59.70):
     - SET_CONFIGURATION 1;
     - SET_INTERFACE alt 1 on interfaces 0 and 1;
     - vendor 'I' read;
     - GET_CUR (0xA2/0x81, wValue 0x0100, wIndex 0x0000, 3 B);
     - SET_CUR sampling frequency (0x22/0x01, wValue 0x0100, 3 B) on 0x86, 0x05, 0x86, 0x05, 0x86;
     - GET_CUR on 0x86;
     - 'I' read;
     - 'I' write wValue 0x32;
     - about 0.4–0.5 s later, CLEAR_FEATURE(ENDPOINT_HALT) on 0x86 and 0x05, which is the stream start.
     - That makes 5 SET_CURs and 2 GET_CURs, and no SET_INTERFACE near the stream start. ETW carries the setup packets but not the data bytes.
     - `tools/db2/db2-getcur.ps1` is the read-only probe drafted from this sequence. It has not been run.
   - **EP3 (9-byte IN):**
     - It is an event pipe: in 42.7 min, one burst of three 5-byte replies, at 15:59:19.612.
     - Nothing in Harvesta's log or Windows' logs at that time.
   - **Windows' logs** (System, Application, WLAN, Defender, Kernel-PnP, Windows Update): nothing from 16:39:20 to 16:41:00, nor at 15:59. The System log has no entry at all from 14:50 to 17:00, and then Store app updates from 17:00.
   - **Rule 8 (HV-037):** no db2-fwver may be in flight when the port cycle is sent; the fwver above took about 1.7 s. So `usbtrace.ps1 -FwVer` must not be used on a run with `HARVESTA_DB2_PORT_CYCLE=1`.
   - **The gig-configuration soak (19:49–22:53, 180 min; v0.4.2, witness on CPU 15, USB and xperf kernel traces):**
     - The run finished: 103 loads, 0 failed, exit code 0. **No DB2 stall** and no reset in 3 hours.
     - **Dropouts: FAIL.** 6 callback gaps over 30 ms (64–117 ms), and no slow callback. RSS 456–1,023 MB, ending at 675.
     - **All of them came in Modern Standby.** The screen turned off after the 60-minute idle timeout (VIDEOIDLE 3600 s on AC and DC; sleep never), and the System log has Kernel-Power 506 (entering Modern Standby) at 20:52:08 and 507 (exiting) at 22:33:31. That made three phases:
       - before it (63 min), the worst callback interval was 19.5 ms and the worst witness wake 10.7 ms;
       - in it (101 min), 263 pause events: 252 late witness wakes (up to 109 ms), 6 callback gaps, and 8 late health ticks;
       - after it (18 min), the worst interval was 17.5 ms, plus 3 late witness wakes in the 5 s after waking.
     - **Each callback gap and late health tick has a late witness wake on CPU 15, of about the same size, within 1 s.** The audio thread was on CPUs 0, 2, 4, 5 and 6 at those gaps. So it is not a hold on the audio thread's core.
     - **The kernel trace at 22:27:03** (the 64.2 ms gap; witness 54.9 ms late):
       - CPU 0 takes interrupt vector 145 every 5 ms (Wdf01000 ISR). It runs a Wdf01000 DPC (routine `0xfffff80047b31140`) after each one: normally 0.8–1.3 ms, sometimes 3.8 or 14.8 ms. The 5 ms rhythm is the DB2's 200 transfers a second. USBXHCI is a WDF driver, so this is most likely the xHCI interrupter DPC, with the Ploytec driver's completion work inside it. The vector has not been mapped to the device.
       - The DPC that began after the interrupt at 9,459,315.9 ms ran **54.8 ms**. While it ran, the trace has no event on any CPU: no profile samples (the audio thread on CPU 2 had a sample every 1 ms before it), no DPCs, no interrupts.
       - 0.5 ms after it ended, CPU 15's timer DPC ran and the witness woke. The timer DPCs on the other CPUs ran in the next 4 ms.
       - So in this state, the other CPUs' timers wait for CPU 0, and one long USB-side DPC on CPU 0 holds every waiting thread. The audio callback waits on the driver's event, which is set from that DPC.
       - In the 600 ms around it, Wdf01000 DPCs used 32 % of CPU 0. Its DPCs were 1 of 33–65 ms, 1 of 8–16 ms, 5 of 2–4 ms, 66 of 1–2 ms and 35 of 0.5–1 ms.
     - **Earlier stalls and standby** (Kernel-Power 506/507 from 4 Nov):
       - in standby: 5 Nov at 21:41:21, and 6 Nov at 03:01:49 and 13:23:55 (the 1.0.2 stall);
       - within 6 s of waking: 5 Nov at 21:53:23 (woke 21:53:18) and 6 Nov at 14:01:44 (woke 14:01:38);
       - awake: 5 Nov at 23:04 and 23:28, 6 Nov at 00:24, 14:06, 14:08, 16:39:40 (the 85 ms pause, with db2-fwver), and the trial and drill stalls of 19:09–19:10.
       - So standby is one trigger for these pauses, not the only one. The 85 ms pause at 16:39:40 matched the same signature, with both the audio thread and the USB handling on CPU 0 frozen.
     - **Nothing on the laptop asks Windows to stay awake.** `powercfg /requests` was empty while the DB2 played on ASIO. Harvesta sets no execution state, so a set controlled only from the X1s for an hour would go into standby.
     - The soak clock adds up UI frame times, so it ran 4 min behind the wall clock: 180.0 soak minutes ended at 22:53:39.
   - **The awake gig-configuration soak (6 Nov 23:35 – 7 Nov 02:35, 180 min; v0.4.4 with keep-awake, timer witness on CPU 15, spinning witness on CPU 14, USB and kernel traces):**
     - The run finished: 101 loads, 0 failed, exit code 0. **No DB2 stall**, no device event, 0 stream errors.
     - **Keep-awake worked.** There was no Kernel-Power 506 during the soak. The laptop entered Modern Standby at 02:40:14 (idle timeout), 5 min after Harvesta closed and released its request.
     - **Dropouts: 1 instead of 6.**
       - One callback interval was over 2 periods: 28.7 ms at 01:05:17. Before it, 6 were 64–117 ms.
       - Intervals over 1.5 periods fell to 3,204, from 11,927.
       - CPU was flat (12.6 % → 13.1 %), and memory was flat (net +45 MB once the loaded tracks are taken out).
     - **The 28.7 ms one was a slow callback, not a pause of the machine:**
       - Callback 506637 itself ran 28.7 ms. It started on CPU 0 and ended on CPU 4.
       - In that second the CPU 15 timer witness was at most 1.3 ms late, and the health tick 1.3 ms late. So the other cores ran normally. This is a hold of CPU 0 only, unlike the standby pauses, where every core waited.
     - **The kernel trace has no record of it.**
       - The 1 GB circular file kept only the last 42 min (01:53–02:35), and nothing went over 20 ms in that window.
       - With WDF_DPC on, the "Wdf01000" DPC of 6 Nov is now named: it is **USBXHCI.SYS**, on CPU 0 only.
       - There were 488,807 USBXHCI DPCs in 2,499 s, about one every 5.1 ms. 95 % of them ran 1–2 ms, and the longest was 4–8 ms. Together they used 25 % of CPU 0.
       - xone_db2.sys itself logged 7 DPCs.
     - **The spinning witness is no use as built.**
       - At idle priority, any other thread on CPU 14 takes the core. So it logged 1,447 gaps of 20–948 ms, and they follow load (the startup analysis at 23:41–23:42), not the audio.
       - The timer witness answered the question by itself.
     - **What follows:**
       - In the gig setting, the remaining risk is the audio callback being scheduled on CPU 0, behind the xHCI DPCs. Software fixes without a system change:
         - keep the callback thread off CPU 0 (an affinity mask set from inside the first callback);
         - or move the xHCI interrupt off CPU 0 (Interrupt Affinity Policy in the registry, which is a system setting and so the user's call).
       - For the next soak, the watch should stop and restart the kernel trace when a slow callback or callback gap is logged, so the trace is not overwritten.
     - **Done in v0.4.6** (with the review notes from Reqs):
       - The driver's callback thread is kept on processors 2–7, the performance cores without CPU 0 and its SMT pair. This is set again whenever the driver calls back on a new thread.
       - Each slow callback and callback gap logs the thread's on-processor time (QueryThreadCycleTime against the rated clock) and its priority.
       - The kernel trace adds CSWITCH+DISPATCHER, and the first 3 glitches each keep a kernel trace of their own.
       - Moving the xHCI interrupt (Interrupt Affinity Policy) is left until after one awake soak on v0.4.6, and is the user's call. Not both at once.
       - How to read the cycles: Windows does not count ISR and DPC time to the thread it interrupts. So low cycles mean either "held by a DPC" or "off the processor". The CSWITCH trace tells those two apart.

- Driver: none newer than 2.9.91.0 found.
- Firmware: unknown for the DB2. Ask A&H support (revision 2.00 now).
- Stall reports: one matching Windows 11 + Traktor thread, unanswered.

## 4. (c) On paper: replacing the driver

- **Windows' own USB Audio 2.0 driver (usbaudio2.sys) cannot drive the DB2:** the DB2 is vendor class FF, not audio class. So there is no WASAPI-without-A&H route.
- **A kernel driver of our own:**
  - It needs an EV code-signing certificate and Microsoft's attestation signing, and it runs in the kernel, where a bug crashes the laptop.
  - The protocol would have to be reverse-engineered.
  - **Not recommended.**
- **A user-mode driver inside Harvesta (WinUSB):**
  - It is possible in principle, because the DB2 streams over bulk/interrupt transfers, which WinUSB handles well; isochronous transfers would be harder.
  - Harvesta would talk to the DB2 directly with no A&H driver, and no kernel code or signing is needed.
  - Costs:
    - **Traktor loses the DB2** while it is bound to WinUSB. Traktor needs A&H's ASIO driver, so switching between the two apps means swapping the device's driver each time (pnputil, about 10 s).
    - The protocol has to be learned. The open-source project's documentation can be read, but its code must not be copied: its licence has to be checked, and it would conflict with Harvesta's closed source.
    - Weeks of work and a new risk area just before a gig.
  - **Not recommended unless the trace proves the driver is at fault and A&H/Ploytec have no fix.**
- **Firmware rewrite:** out, as agreed (closed, could brick the mixer).

## 5. Already done in Harvesta (mini PC, not yet on the laptop)

- **HV-023:** a DB2 that stops in mid-set is reset after 1 s, with no reopen first. A stream that opens silent is reset after 3 s. Expect the sound back about 7–10 s after a stall.
- **HV-013(a):**
  - A track's memory is no longer reserved twice over: about 400 MB less with four decks loaded.
  - A stopped deck costs no CPU once silent: decks C and D added 24 % before.
  - The ASIO callback thread joins Windows' "Pro Audio" scheduling, power throttling is off, and the whole process opts out of power throttling. This should keep the audio on the i7-1260P's fast cores.
- **HV-034:** Harvesta's own reopen path leaks no handles (WASAPI test: 30 reopens, flat). The roughly 18 handles per stall episode on the laptop come from the ASIO side. The same test can be run on the laptop with `HARVESTA_DEVICE` set to the DB2.
