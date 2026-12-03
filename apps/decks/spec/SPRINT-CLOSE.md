# Sprint close-out (DEV1, 3 Dec 2026)

Tip: integ-1.2 5c116aa5 (merge of hv289-rig 8bf1f234 over 298841bf). Not pushed, no RC staged, nothing to Release Gate.

Last suite: two clean full suites at b2ee6231: 1565 passed, 0 failed, 79 ignored (x2). Later commits (7d13419a, 8bf1f234) add only the screenshot hooks (`app/src/shotstate.rs`, `--shot-state`; test support, no drawing change); no suite was run on the merged tip.

## Open items
- Parallel: parallel2-full 15.85 % vs Traktor (known FAIL, recorded 100 %). It compares Full decks against an Advanced-deck capture; there is no Traktor capture of Parallel with Full decks, and the user was asked on 3 Dec and said "No, skip it": HELD, off the gate list, self-regression golden only. All other mixer layouts are under 2 % (Mixer 1.012, crossfader row 0.930, Extended 1.105, Parallel top 1.753).
- Trace-audit FAIL list (b2ee6231): `C:\Harvesta-portable\checker\hv-fails2.txt`. 20 FAIL, 190 not-checkable. Several (LAY-002, TBL-004, LAY-012, RIG, RHD/RHP) were fixed after that check; mixer text-box rows (MIX-001/002/004/006/039/052/054/107/121/180) differ only where the repo gate masks text per MIX-008. Re-check needs a new exe built from this tip.
- Not-checkable rows: reachable only with the new hooks (`ticks=EFX`, `rig`, `x1=both|one|nodriver`, `expand`, `skin=mixer|mixer4`, `first-run` with `--layout Mixer`).
- VMX-039 (Vinyl with mixer vs set10 render): not verified; the skin-hook renders were not compared. Other VMX rows are BUILT by code reading only.
- Spec: LAY-011 SUPERSEDED by RIG-003; TBL-002/RCG-001 Decks column per DKA-001 (298841bf).
- About 143 rows on other screens still unmarked.
