# Test window, Sunday night 8 Nov 2026 (draft)

The user asked for one test window that covers a series of things rather than a single soak. Reqs owns this plan and Dev runs it. It covers Harvesta v0.4.7 on the Carbon, at the user's normal settings. v0.4.7 is v0.4.6 plus the callback_wobble health line (see Part 2).

**Rules for the night**
- Change one thing per segment. Each segment gets its own health log folder and keeps its own glitch traces.
- Run the hands-on part first, while the user is at the laptop, then the unattended part.
- Nothing changes on the laptop without the user's OK in Dev's chat. The optional items at the end are off unless the user picks them.
- Read every slow_callback or callback_gap entry with the reading table in BACKLOG.md HV-032 (cases 1 to 5).

## Fast builds for the night (the user, 7 Nov: "rapid extreme and fast development")

The user wants as many changes as possible ready to test on Sunday. Feature freeze is **Sunday 16:00**: whatever isn't merged, tested and on the laptop by then drops out, and the night runs on what is in. Each item is tested in Part 1. Part 2's A/B compares one setting within the same build, so the extra features don't confuse it, but none of them may touch the audio callback.

Ranked by value for the night, with the files each one most likely touches, so they can be built in parallel without two writers on the same files:

| Rank | Item | What ships | Main files | Part 1 test |
|---|---|---|---|---|
| 1 | **HV-008 X1 module**, core gig controls | Both X1s through NI's own driver (route proven in f4610a7), told apart by serial. Play, cue, sync, loops (including pressing the active size again to end it, HV-018), browse/load, the FX knobs, and LEDs, per reference/parity/x1mk1-map.json and Traktor's default mapping. The Preferences page can wait. | new x1.rs, ui_controller.rs | item 4 |
| 2 | **HV-042** "DB2 starting" state, and a stuck start fixed by itself | No callback 1 s after open → port cycle at once. A visible "DB2 starting" state until the first callback. | audio.rs, db2.rs, ui_master.rs (Dev's area, with v0.4.7) | item 2 |
| 3 | **HV-033** SYNC stays on | **Already built** (e2f9f4d, 6 Nov, in v0.4.6): SYNC kept through the AUTO/MASTER handover and through Reset deck on load. Needs only the test. | (done) | item 4 |
| 4 | **HV-021** faster track load | Reuse the collection's stored BPM, grid and key instead of re-analysing (option 1). | track.rs, collection.rs | new item 4b: time 5 loads before and after |
| 5 | **HV-040** waveform colours | Bass red, treble blue, as the user's Traktor 3.11.1 (ColorMode 3). | widgets.rs, wave.rs | item 4, by eye next to Traktor |
| 6 | **HV-026** one copy at a time; **HV-009** window remembers size and position | A second start brings the open window to the front. Size and position are restored. | main.rs, app.rs | new item 5b |
| 7 | **HV-019** smooth waveform, if time | Draw from track-anchored bins with a sub-pixel offset, and seed the grain by track position. | wave.rs (after rank 5, same file) | item 4, by eye |

Left out on purpose:
- the installer items (HV-022, HV-027, HV-028), because they're slow to test safely;
- HV-031 (recording in External mode), which needs routing work;
- HV-044, which is a system change and needs requirements first.

**Correction to Part 1 item 4:** Harvesta doesn't drive the X1s yet. The app only sees them on USB ("the X1 module is not driving them yet"). Item 4 is only possible if rank 1 lands. Without it, the mix is played from the mouse and keyboard, and the X1 parts move to the next window.

## Part 1: with the user at the laptop (about 75 min, Wi-Fi on)

| # | What | How | Pass | Items | Time |
|---|---|---|---|---|---|
| 1 | v0.4.7 smoke check | Start Harvesta and play a track through the DB2. Dev reads the health log over SSH while Wi-Fi is on. | Sound within about 2 s. The health log shows audio_cpus = 2–7. powercfg /requests lists Harvesta under DISPLAY and SYSTEM. | HV-032, HV-043 | 5 min |
| 2 | Starts and handover | 10 starts in a row, plus 1 after the laptop has woken from sleep (the silent start on 7 Nov came after overnight standby): 4 straight after quitting Harvesta, 3 after Traktor has played and been quit, 2 after a DB2 power cycle, 1 through a quick restart while a deck plays. For each start, note the first_callback time and whether it was silent. | No start silent for more than about 2 s. If one is, note what the screen showed meanwhile. | HV-042, HV-023 | 15 min |
| 3 | DB2 loss and return | With a deck playing: pull the DB2 cable for 2 s, then 30 s. Switch the DB2 off and on once. | Banner says it's waiting, not "switch it off and on". No pnputil while it's absent. Sound back within 2 s of the DB2 returning. The logged silence matches what was heard. | HV-038 | 10 min |
| 4 | Mix with both X1s | The user plays a 20-30 min mix only from the X1s, the way they play in Traktor. Include loops (press 4, then 4 again to end it; also 8), SYNC on both decks across several track changes, and the Mix Recorder for 2 min. | The gig controls behave as in Traktor. A repeated loop size ends the loop with no jump. SYNC stays on across new tracks. The recording is easy to find and plays back as heard. No dropouts in the health log. | HV-008, HV-018, HV-033, HV-031, HV-041 | 30 min |
| 4b | Track load time (if HV-021 is in) | Load 5 collection tracks onto a finished deck and time each one, from drop to playable. Load each track twice: the first load after the install fills the cache, and the second shows the fast path. Before the X1 mix in item 4, run Analyze on the set once so its loads are fast. | The second load is clearly faster (Dev measured about 2.0 s to 0.5 s), with grid and key unchanged. | HV-021 | 5 min |
| 5b | One copy, window place (if HV-026/009 are in) | Start Harvesta a second time while it runs. Move and resize the window, quit, and start again. | The second start brings the open window to the front, and no second copy runs. The window comes back where it was. | HV-026, HV-009 | 3 min |
| 6a | Pre-gig check | Help > Pre-gig Check before the mix. | Every line passes, or says plainly what to fix. | HV-049 | 2 min |
| 6b | Devices page | Help > Devices. Press Test LEDs. | It shows the DB2, both X1s (by serial) and the laptop, with drivers and firmware. Both X1s light up. | HV-046 | 2 min |
| 6c | X1 mapping editor | Controller Manager > Kontrol X1 MK1. Press a few controls. | The picture matches the hardware (FX 2x2 order, where SHIFT and HOTCUE sit), and pressed controls light up on screen. Answer the 3 questions: SHIFT+SYNC taps the grid or the tempo? "Swap Sides" swaps the units or one unit's halves? | HV-048 | 5 min |
| 6d | Record what you hear | Mix Recorder > Source External, External Input = the pair carrying the DB2's mix (try 1/2 first). Record 1 min while moving a DB2 EQ and fader. | The playback has the EQ and fader moves in it. Note which input pair worked. | HV-031 | 4 min |
| 6e | Preview in headphones | Output Routing > Output Preview: pick a pair. Press that channel's CUE on the DB2. Preview a track in the browser. | Heard in the headphones, not on the main mix. | HV-053 | 3 min |
| 6f | Key highlight | Shift a playing deck's key. | The browser highlight follows the shifted key. | HV-056 | 1 min |
| 6g | Crash safety | While a deck plays and after a collection edit, end Harvesta from Task Manager, then start it again. | The edit and the played tracks (history) are still there. The power plan is back to the previous one. | HV-052, HV-044 | 3 min |
| 6h | Power plan and lid | While playing, check the power plan, then close the lid for 5 s. | The DJ USB audio plan is active while playing. The sound carries on with the lid closed. After quitting, the previous plan is back. | HV-044 | 2 min |
| 6i | Layout next to Traktor | Decks Layout and Mixer options side by side with Traktor: deck sizes, 4 decks in Small and Essential, tempo fader off, no mixer column, waveform background. | Each looks and behaves the same as Traktor, straight away and after a restart. | HV-015, HV-016, HV-025, HV-029, HV-024 | 15 min |
| 6k | Waveform colour modes | Decks Layout > Color Mode: switch through Ultraviolet, Infrared, X-Ray and Spectrum, each next to the same mode in Traktor. | Each looks like Traktor's. Note any that don't, especially the three Dev drew from the manual alone. | HV-020 | 4 min |
| 6l | Wave 3 details next to Traktor | (1) Audio Setup > Swap Channels: check the five buttons, especially the centre one, against Traktor's. (2) Move Cue: Harvesta has separate BWD and FWD commands, while Traktor has one Move control; say which feels right. (3) The header MIDI icon flashes while an X1 is used. (4) The LIMITER label under MAIN (Transparent shows LIMITER). (5) Maximizer: the 12 dB range, by ear. | Each matches Traktor, or the note says how it differs. | HV-020 | 6 min |
| 6m | Look next to Traktor (rc.10) | Essential layout, Harvesta and Traktor side by side at the same window size. | Same fonts (Segoe UI Semibold), row heights and positions. The waveform shows as much time as Traktor's (the zoom was 3.7x too close before). Essential decks show Traktor's compact loop size box instead of mouse IN/OUT; say if you miss IN/OUT. | HV-064 | 5 min |
| 6n | Effects: RST and buttons | Next to Traktor: which effects have RST, whether RST resets D/W, and whether Turntable FX's BRK, RCK and REW are toggles or held buttons. | Each matches Traktor, or a note says how it differs. | HV-059 | 5 min |
| 6o | MIDI mappings from Traktor (optional) | If you have a Traktor .tsi with a generic MIDI controller (export one from Traktor's Controller Manager if not), import it: Controller Manager > Add... > Import from Traktor (.tsi)... | The assignments arrive with the right commands. The Import Report lists anything not brought in. | HV-062 | 5 min |
| 6p | Loop Recorder button | Use the Loop Recorder: record, then press its one DEL/UNDO/REDO button a few times, and right-click it. | It behaves as in Traktor: one button cycles undo and redo, and right-click deletes. | HV-064 | 2 min |
| 6q | Effects, by ear | Play the same track through each effect in Harvesta and in Traktor, at a few knob settings. Start with Delay, Reverb, Filter, Flanger, Gater and Beatmasher. | Each sounds and responds like Traktor's. Note any that don't, especially Tape Delay, Bouncer and Turntable FX. | HV-059 | 10 min |
| 6r | 64-beat loops | Step past 32 on the deck's loop row and on the X1 LOOP knob. Loop with sync and key lock on, then press 64 again. | 64 comes after 32 and the knob stops there. The loop plays seamlessly, and pressing 64 again ends it. | HV-067 | 3 min |
| 6j | Browser font | Preferences: change the browser font. | Applies at once and stays after a restart. | HV-057 | 1 min |
| 5 | Quit check | Quit Harvesta. | powercfg /requests is empty. | HV-043 | 1 min |

Each X1 control that doesn't work as in Traktor gets a line in the notes, with what Traktor does instead.

> **Dropped, 7 Nov.** The user said: "skip soaking." Part 2 below doesn't run. It stays here for reference, in case soaks come back later.

## Part 2: unattended (about 3 h, user away, laptop untouched, Wi-Fi off as on 7 Nov)

A single script runs the four segments back to back. It runs as a scheduled task in the user's session, so it needs no SSH or Wi-Fi. It switches one setting between them, and each segment gets its own folder and its own USB and kernel traces.

The script holds its own keep-awake request (SetThreadExecutionState with CONTINUOUS, SYSTEM and DISPLAY) for the whole run and releases it at the end. Without that, the screen could go off in the roughly 10 s between segments, when no Harvesta holds a request, and Modern Standby would then throttle the script. No setting changes.

Segments 2-4 each start Harvesta cold on the DB2, which gives three more unattended HV-042 starts with first_callback logged.

| Segment | Setting | Time |
|---|---|---|
| A1 | v0.4.6 as shipped: audio thread on CPUs 2-7 | 45 min |
| B1 | Same, with HARVESTA_AUDIO_CPU0=1 (thread left where the driver puts it) | 45 min |
| A2 | As A1 | 45 min |
| B2 | As B1 | 45 min |

Alternating A and B spreads anything that drifts through the night over both settings.

For A and B, compare:
- dropouts, meaning intervals over 2 periods;
- intervals over 1.5 periods (3,204 in 3 h on 7 Nov);
- the wobbles (below), each sorted into the HV-032 reading-table cases.

Be clear about what this can show. At about 1 dropout per 3 h, 90 min per setting can't prove a difference in dropouts.

Only callbacks over 20 ms (slow_callback) or gaps over 30 ms (callback_gap) get a log line with cycles and priority, and on 7 Nov that was 1 entry in 180 min. So the case sort needs more data, and three additions provide it:
1. **v0.4.7's callback_wobble health line.** For intervals over 1.5 periods, at most one line a second (the worst one), with interval, busy, ran, priority and processors. It doesn't trigger anything: glitch traces are still kept only for slow_callback and callback_gap.
2. **A 2 GB circular kernel trace per segment**, up from 1 GB, so that with CSWITCH on it covers most of 45 min. That's about 16 GB for the night, with 171 GB free.
3. **A per-segment script** that cuts the kernel trace around each wobble and sorts it. For each wobble it gives the time from ready to switch-in, the DPC/ISR time on that CPU, and the wait reason.

Together these give hundreds of sorted wobbles per segment, enough to compare A and B.

A gap is sorted differently from a slow callback. Between callbacks the thread waits in the driver by design, so "ran ≪ wall" is normal there. A gap is sorted from the trace instead:
- readied late, on the driver or DPC side: case 2;
- readied on time but run late, i.e. preempted: case 4.

The case counts decide the next step:
- case 2 naming USBXHCI: the xHCI interrupt move;
- case 4: a priority fix;
- case 3: a fix in Harvesta's own code;
- case 1: the VBS check.

## Optional, only if the user picks it that night

- **HV-039, 480-frame buffer (updated 7 Nov):** Harvesta's own buffer setting can't change it, because the driver pins 512. The trial is a registry change instead: Dev sets DefBufferSize 480; the user opens Traktor with no track loaded and reads Audio Setup; then Dev runs a 60 s Harvesta check and compares it with 512. It is kept only if it's better and Traktor accepts it, otherwise it's reverted with one value. About 10 min. The old plan was: It changes the driver's registry value, which Traktor shares, so it needs the user's OK and must be put back afterwards.
- **Not on Sunday:**
  - VBS off: a security change that needs a reboot. It's only worth doing if the night shows case 1.
  - LatencyMon: a download, and it can't run alongside xperf.
  - The xHCI interrupt move: decided from the night's results.
  - Traktor's own 3-hour run: needs a night of its own.

## Tooling Dev builds before Sunday

- The Part 2 script (chain v2):
  - four segments, with the env var switched between them;
  - a separate folder, USB trace and 2 GB kernel trace for each segment, with glitch traces kept per segment;
  - its own keep-awake request for the whole run;
  - no spinning witness.
- v0.4.7: v0.4.6 plus the callback_wobble line.
- A one-page summary per segment:
  - counts over 2 and over 1.5 periods;
  - the wobbles and slow entries sorted by case;
  - first_callback times for Part 1 item 2 and the cold starts of segments 2-4.
- A checklist for Part 1 that the user can tick on the laptop or phone.

Dev starts the tooling once the user OKs this plan.
