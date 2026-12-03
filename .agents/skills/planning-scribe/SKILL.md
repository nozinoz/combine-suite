---
name: planning-scribe
description: Maintain docs/ROADMAP.md, BACKLOG*.md, choice sheets, and release plans while preserving verbatim user quotes, source tags, and verified commit hashes (TA-17..TA-21).
---

# Planning Scribe Rules

When updating `docs/` (`ROADMAP.md`, `BACKLOG*.md`, `plan-*.md`, `choice-sheet-*.md`):

1. **Quotes (TA-18):** Only use quotation marks for the user's exact verbatim words. Mark paraphrases as *"user meaning, not verbatim"*.
2. **Source tags (TA-17):** Every relayed sitting note or decision must include a one-line source tag (sheet/file name + date).
3. **Bug reports (TA-19):** Log user-reported symptoms as their own backlog row with the user's words first—never bury them inside "verification" or "layout" rows.
4. **Commit & tag accuracy (TA-20, TA-21):** Verify row IDs against `BACKLOG*.md` before citing them, and record the exact commit hash / tag when marking any item `DONE` or `RELEASED`.
