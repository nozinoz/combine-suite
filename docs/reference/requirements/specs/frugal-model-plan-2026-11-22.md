# Frugal model plan (user, 22 Nov 2026)

The user, verbatim: "I am burning tokens faster and faster every week. Instruction all the agents with a frugal buy effective model plan that will see us do the work but make really effective use of our token usage. With a sonnet and haiku being the standard at least. Present your plan with the exp3ctation thwt we will proceed work, prioritising STEM rea and development and working on the backlog."

## Models and effort
| Job | Model | Effort |
|---|---|---|
| Greps, file lists, log scans, manifests, status checks, running a test script and reading its result | Haiku | low |
| Coding, tests, code review, REA reading, research notes, specs, backlog edits | Sonnet | low to medium |
| Release Gate (validate, publish, verify) | Haiku | low |
| Deep design or a hard bug no cheaper model solved | Opus, one agent, only with V2.0 REQ's OK, one task | medium |
Set on 22 Nov: Packaging = Sonnet/medium, V1+ REQ = Sonnet/low, Release Gate = Haiku/low. Developer and test sessions start on Sonnet (Haiku for mechanical work). Opus is never a default.

## Rules that save the most
1. Idle chats stay idle (V3.0 planning, Feature review, old DEV sessions). No new session without a task and a size.
2. At most 3 working at once: stems, backlog development, and one REA or test run. Release Gate is on call only.
3. No polling, no monitors, no sleep loops. Start long work in the background and end the turn.
4. No subagent fan-outs and no multi-agent workflows. One reader, one writer per file set.
5. Read line ranges and grep first, never whole large files; never re-read a file already read in the session.
6. Reports under 150 words: result, numbers, what the user must decide. Evidence goes in a file, not in chat.
7. Tests and benches run as scripts on the Yoga and mini PC, which cost no tokens; a model reads only the summary line.
8. One cap per task: the sizes XS/S/M/L carry a turn budget (XS 5, S 15, M 40, L 80 tool calls). At the cap, stop and report.
9. Questions to the user go through V2.0 REQ, once, complete (existing rule).
10. Music files, `_Serato_`, competitor-app rules and the soak caps are unchanged.

## Priorities (order)
1. STEMS research and reverse engineering (REA): the Photon models (11 .model4 files, C:\Users\Public\Documents\BorisFX\iZotope\models, covered by the alliance), Ozone 12's three small stem models, HT-Demucs. Output: format and runtime notes, then the HV-190 bench (quality on the 50-clip set, speed on the Yoga, DirectML).
2. STEMS development: HV-178 pin plus HV-145/HV-173 on integration int.5 (Instant accepted there), HV-142 speed work, two engines selectable in Preferences, a fast live separator and a highest-quality preparation one.
3. The backlog, in V1+ REQ's order: finish 1.1 (HV-187 rename, HV-156 Loop Deck, HV-165 Fix it for me, single-download release page, keep-rule script), then 1.2.
Paused still: Forage and Serato Studio/Maschine teardown, Crate, v3 planning, Photon-style new products.
