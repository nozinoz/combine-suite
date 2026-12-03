# V2/V3 planning handoff: from Harvesta-Reqs to V2.0 Planning (13 Nov 2026)

From 13 Nov the V2.0 Planning session owns all v2 and v3 planning (BACKLOG-v2.md, BACKLOG-v3.md, ARCHITECTURE-platform.md, MODULES-v2.md). Harvesta-Reqs keeps v1 (BACKLOG.md) only. This file lists everything about v2/v3 that was decided, logged or tested in the Reqs chat, so nothing is lost. The user's words are quoted where they set a decision.

## 1. Decisions the user made in the Reqs chat

| Date | Decision (user's words) | Where it's logged |
|---|---|---|
| 13 Nov | "V1.0 is still be parity ( as close as we can be) with V2.0 being next generation including the four seams." | V2-060; memory |
| 13 Nov | V2.0 gets its own repository, copied from v1's code once v1.0 parity is done: "yes, own repository". | V2-060; ARCHITECTURE section 7 |
| 13 Nov | Combine Pro is personal and never distributed: "this tool is for me to run personally.. i want to use all the tools directly, and only recreate where its absolutely necessary." So GPL code may be built in; the open/closed licence question is closed (private). | V2-060; ARCHITECTURE section 13 |
| 13 Nov | One program, not a set of tools: "i mean incorporate their code as elements into the modules and engine. i dont want a mix of disjointed tools loading on my laptop." Hidden workers of Combine Pro's own exe are fine for crash safety. Closed products (Ozone, Live, Melodyne) can't be built in; open-source equivalents are used, a plugin slot is a later option. | ARCHITECTURE section 13a |
| 13 Nov | Name stays "Combine Pro" ("keep it Combine Pro... i alternate and shorten the names"). | V2-060 |
| 13 Nov | Data streams as low-latency as possible; the user's rule: "a module would hold two connections: a reliable one for what exists and what state is it in, and a fast lossy one for what's happening right now". | V2-063; ARCHITECTURE section 11 |
| 13 Nov | The engine's own screen as a mixing console, Ableton-style concept, own look: "I like the look of ableton luve.. the master mixing deck look." | V2-066; ARCHITECTURE section 15 |
| 13 Nov | Mastering suite: v1 keeps Traktor's own Maximizer only; the mastering suite and plugin host are V2 (HV-090 in BACKLOG.md points here). External-mode limiter default stays Transparent in v1. | HV-090, HV-078 |
| 13 Nov | Controller Manager rework postponed to v2 entirely: "Leave controller manager as it is for now. Postpone it to v2.0 completely". | V2-054; HV-078 |
| 13 Nov | Soulseek: step 1 (watch a downloads folder, "New arrivals") chosen; step 2 (search inside Crate) stays a candidate. Since the one-program rule, step 2 would need a Soulseek client built in (slskd as a helper program is out). | V2-058 |
| 13 Nov | Pioneer gear: "If it's simple, put it in V1. If it's complicated, put it in V2." Simple part = HV-091 (v1: Pioneer controllers and mixers in MIDI mode, rekordbox XML export). Complicated part = V2-069 (CDJs in HID mode, writing the CDJ USB format, Pro DJ Link). Pro DJ Link is multi-device, so likely v3. | HV-091; V2-069 |
| 13 Nov | The three tranches: v2 single laptop, single user; v3 multi-laptop, multi-user. | memory; your split |

## 2. Items Reqs added to BACKLOG-v2.md (now yours)

V2-058 Soulseek in Crate · V2-059 want list import and curated playlists with status markers · V2-060 platform direction (four seams) · V2-061 engine as a service · V2-062 one engine, many modules · V2-063 data streams and timing · V2-064 latency budgets and early measurement · V2-065 performance capture (record and replay the commands) · V2-066 mixing-console screen · V2-069 Pioneer (complicated part). Also notes added to V2-019 (rekordcrate), V2-030, V2-037, V2-051 (scripts on the command list), V2-054.

## 3. Documents and research Reqs wrote

- `reference/requirements/ARCHITECTURE-platform.md` sections 1–15 and 13a (code review of rc.40 and the four-seam plan). Sections 16–18 are yours.
- `reference/research/v2/low-latency-sync-survey.md`: survey of Link, Snapcast, AES67, VR streaming, jamming tools, OSC/RTP-MIDI, Pro DJ Link, lighting, web control, IPC. A light run; gaps listed in the file; not checked by Reqs.
- `reference/research/v2/freedj-3000.md`: time-stretch and rekordbox reader review (ideas only; GPL).
- `reference/requirements/user-comments/2026-11-13-traktor4-social-post.md`: 13 ideas from comments on NI's Traktor Pro 4 post. Themes for v2/v3: hardware freedom, never abandoning gear, no accounts or activation, a standalone box (far future).

## 4. Tests run on the mini PC for v2 decisions

All on the mini PC, evaluation only, files under `C:\HvCapture\eval\`.

- **Time-stretch:** Harvesta's key lock (Signalsmith) and Ableton Live 12 (Complex Pro) at -30/-10/+10/+30 % on two tracks, plus references. Level-matched sets: `stretch\out\harvesta-6dB` and `stretch\out\live-6dB`. Live's exports peak at full scale (clipped at export). Harvesta key lock costs about 1.1–1.3 % of a mini PC core per deck. zplane Elastique Pitch demo exports not made. The user hasn't listened yet; their verdict decides whether a zplane élastique licence is worth pursuing.
- **Mastering (Ozone 12 Advanced, trial mode, in Live):** Master Assistant chose "EDM": Master Rebalance, Equalizer, Impact, Imager, Clarity, Stabilizer, Dynamic EQ, Maximizer. On test track B: +6.35 dB louder (rms -15.4 to -9.1 dBFS), clipping removed (2,629 full-scale samples to 0), crest factor 15.4 to 9.0 dB. Live's process CPU about 5 % with Ozone on against 2.2 % off (mini PC, one track). Files: `master\B_ozone.wav` against `stretch\out\live\B_ref.wav`. Live crashed or closed itself twice that day (10 report files, not read).
- **Installed on the mini PC (user's OK, licences accepted on their behalf):** Ableton Live 12 Trial 12.4.16 (+ Ableton USB Audio Driver, user said keep), Ozone 12 Advanced 12.2.0 (VST3 only, trial mode), zplane Elastique Pitch 2.5.2 demo, Melodyne 5.4.2 (installed by the user; not tested).
- **Downloaded, not used:** zplane élastique Pro v3 SDK direct-API documentation (PDF) in Downloads; AudioShake developer page read (cloud API, local inference SDK, Python tool; Windows/offline support not stated).

## 5. Open for you (V2.0 Planning)

1. The v2/v3 split itself, and confirming with the user that two users on one laptop moves to v3.
2. Licence for paid SDKs, if the user wants them: zplane élastique (most realistic), iZotope (likely no), AudioShake local SDK (ask about Windows and offline). Reqs offered to draft the emails; the user hasn't answered.
3. The user's listening verdicts on the stretch and mastering files.
4. Melodyne note-detection test (not started; it may need a sign-in).
5. Whether to read Live's crash reports (relevant to plugin hosting stability).
6. Measurement still owed for v2/v3: control-to-sound delay on the Yoga, locally and over the network (V2-064).

## 6. How Reqs will route from now

- Anything v2 or v3 that reaches Reqs (the user, Dev, the feature-review session, Harvesta-test) goes to V2.0 Planning by message, with the user's words quoted.
- Reqs keeps: v1 backlog, v1 builds and tests, v1 user checks.
- Items that touch both (for example HV-091 Pioneer simple part in v1, V2-069 the rest) are cross-referenced by ID in both backlogs.
