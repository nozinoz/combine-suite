# V1+ REQ handoff, 24 Nov 2026

## Role
V1+ REQ = Harvesta 1.x requirements chat. I curate `reference/requirements/BACKLOG.md` (planning repo, private nozinoz/harvesta-planning, cloned at C:\Claude\Combine\1-planning, branch main: pull, edit, commit, push). I report to **Strategy** (local_d6ac0033-7f69-460a-9687-04334e7fdd45), not V2.0 REQ. Strategy decides order, scope, release content and builders; it relays the user's words. Packaging (local_fa0ca665-f711-49f7-8b16-7a5adaf32e55) assigns DEVs and runs builds/sittings. Only Release Gate (local_36464e59...) publishes, on a go naming the version. **1.1 is HELD by the user**; nothing goes to the Gate.
Style: short replies, short BACKLOG edits, Sonnet/low effort, no polling, no fan-outs. Questions for the user go to Strategy, once and complete (advice, what changes or downloads, reversible or not). Nothing irreversible without a confirmed answer.

## How I edit BACKLOG.md
Write a Python script (Write tool, scratchpad), run with `python -I`, split on '\n'; rows have 6 parts split on ' | ' (c[3] scope, c[4] status, c[5] notes); prepend notes with `c[5]=note+' '+c[5]`. Checks: no control characters; every `| HV-` line has 6 parts and ends in '|'; write with `newline=''`. `git pull --ff-only` first; add only BACKLOG/stock-take; commit trailer `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Shell heredocs failed once; use the Write tool for long text.

## Rules that bite
- "Accepted" must name the COMMIT and say whether it is an ancestor of origin/v1.1-integration. No acceptance without full-suite counts at the tip.
- Check test preconditions before calling a run clean; check code-state claims in git with a named commit.
- Never delete/move/rename a song; DB2 MIDI read-only; no agent creates accounts/keys; downloads need the user's OK unless a standing OK says otherwise; no licensing/trademark recommendations; use only the user's own images; heavy jobs off by default; never touch Lenovo software except DJ/Gig mode.

## Where things are
- Stock-take: reference/requirements/STOCKTAKE-1.1-2026-11-23.md (sections A-I; I = the 24 Nov decisions index).
- Merge audit: C:\HvCapture\listen\1.1-integration-audit-2026-11-23.md.
- Specs: reference/requirements/specs/ (loopdeck-layout-approved, patterndeck-requirements, patterndeck-design-draft). Research: reference/research/ (sooperlooper, patterndeck studies). Strategy's handoff: reference/handoff/strategy-chat-handoff-2026-11-24.md.
- DEV3's HV-157/158 prep: code repo, origin/dev3/study-queue, reference/research/v2/eval/hv157-158-looper-sequencer-prep.md (f17ad6f2, 18 Nov, older than the Loop Deck work).

## Pending with me
- Send Strategy ONE short note with the updated order and an honest calendar guess (earlier guess 7-10 weeks for the wide 1.1) once Packaging has dispatched waves. NOT yet sent.
- Record results as they arrive, each with the commit and in-integration yes/no: Loop Deck layout builds (v1.1-loop-layout, trims v1.1-loop-trim, sync v1.1-loopdeck-sync), HV-185 and HV-144(b) re-acceptance after the final-line suite, HV-179 closing run, HV-136/164 closing run, X1 loop mapping table for the user, HV-213 merge.
- Waves from Strategy: W1 HV-137, 138, 169, 180(service now chosen); W2 HV-170, 181, 182 (model-free), 133 (audio), 135; W3 HV-160, 141. HV-181 now on MusicBrainz. Sequence HV-180 then HV-181 before HV-197.
- User OKs still to ask via Strategy when a wave reaches them (one complete question each): HV-160 Icecast test download, HV-182 model download and labelled set, HV-133 M5 DB2 read-only sitting, HV-180/181 optional keys.
- HV-192 open, not reproduced (untested triggers listed on the row). HV-198 spec only. HV-139 stays reopened until the slope governor is proven (levels/hold/slope cherry-picked by DEV1).
- When 1.1 rows are final: send Packaging and the Gate the held/dropped list and the CHANGELOG-bullet-to-row map. Held or dropped, never in notes: HV-108, HV-123, HV-173 per-song redo, HV-184, HV-156 hidden parts. Product name in notes is "Harvesta".
- HV-158 Pattern Deck stays 1.2, no build.
