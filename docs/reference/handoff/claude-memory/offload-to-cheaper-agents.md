---
name: offload-to-cheaper-agents
description: User wants subtasks run in cheaper subagents (sonnet/haiku) to conserve Claude usage
metadata:
  node_type: memory
  type: feedback
  originSessionId: 819acb52-b10d-4019-bb95-92c48e7a5ca2
  modified: 2026-11-03T22:03:10.708Z
---

Offload subtasks (searches, manual/code reviews, REA lookups, file surveys, data extraction) to lesser agents via the Agent tool's `model` override (haiku for mechanical lookups and extraction, sonnet for review and analysis). Keep the main (Opus) thread for decisions, design and integration.

**Why:** The user asked on 2026-11-04 to conserve Claude usage. The earlier parity review used 5 full-model agents (about 250–300k tokens each).

**How to apply:** Default every Agent call to `model: "sonnet"` or `"haiku"` unless the task needs deep design judgment. Give tight briefs and size limits on reports, so less comes back into the main context.

Related: [[harvesta-gig-goal]]
