# Packaging handoff, 28 Nov 2026 (short)

## Published
- 1.1.0 published (tag v1.1 = 148c52e4, origin/main 3970b4ec, Harvesta-Setup-v1.1.exe). Nothing else published.

## 1.1.1 (not published, not tagged, nothing pushed)
- Branch release-1.1.1, worktree C:\Claude\ArtCraft\wt-rel111. TIP 92454913 = candidate 4.
- Chain: 9f4b2397 (HV-240/244/245/247/248/251/254a) + DEV-C hv1111-c (HV-260 wheel, 263 header/title, 257 installer Start fresh/Keep) + DEV-B hv1111-b (261 Maximizer Ceiling/Release, 262 loop folder, 265 heat panel, 268) + DEV-A hv1111-a (258 Preferences = own window, 264, 266, 267, 269) + 414700d9 (HV-250a health line) + hv1111-a2 (274/275/276 resizable window min 704x540, no overflow) + hv1111-c2 ce1870c2 (HV-277 install test isolation) + hv1111-a3 (c703870e bottom bar = HV-278; 92454913 Your controllers list = HV-279).
- Full suite at 92454913: 1443/0/78 (run 1), 1443/0/78 (run 3); run 2 = only the HV-253 flake. Exe C:\HvCapture\rel111-final4\harvesta_pro.exe 59,790,490 B, sha256 3b63419ce9d7ceae621cb785e86b3ba13e20e79d0fcd9edc2b02b44e332f8439, commit=92454913 dirty=no.
- C:\Harvesta-portable\harvesta_pro.exe is now CANDIDATE 4 (92454913, sha 3b63419c..., +README-candidate.txt). Candidate 3 (c94a07c5) was replaced.
- Candidate 4: gate PASS at timer 15.6 ms (deck 10.5 %, health 1.93, WS 236 MB, ceiling 260), smoke PASS, title "Harvesta" exact. Not run: single-instance, stems row (passed on cand. 2/3: 1.48 GB).
- Gate history: candidate 2 (414700d9) gate x3 PASS (health log 1.81-1.93), stems 1.48 GB, 8 speed gates PASS, smoke PASS. Candidate 3: PASS-EQUIVALENT (box timer 1.0 ms from other apps, same-minute A/B vs cand. 2 clean; user chose A; ceilings never raised).
- NOTHING RUNNING. NEXT: the user's last on-screen check with the portable copy; then Release Gate redoes the dry run for 92454913 (it prepared one for candidate 3) and I ask Strategy/user before ANY publish step.

## Open decisions / unverified
- User's on-screen check of the final exe (resize grip, Layout Manager, Controller Manager, FX/stem panels, keyboard learn) via the portable copy; checklist C:\HvCapture\dev1-prefs-window-checklist.md (sections G, H).
- HV-280 (his OK): "Built-in controller" instead of the model name; no driver version.
- Single-instance second-launch not run (unit-tested by DEV2). File > Exit tested by the user himself.
- Gate to repeat on the PUBLISHED build on a quiet box (15.6 ms timer). HV-250 health-log trims in 1.2. Flakes: HV-253 (testrun 1928), HV-254b, HV-273 (hv156 visual).
- Fresh-install Maximizer default ceiling -1.0 dB (peaks 0.7 dB lower than 1.1); existing settings keep -0.3.
- Mini PC memory is tight (Claude sessions); Brave must be closed for gates.

## Crate / combine (PARKED by the budget hold)
- Crate repo C:\Claude\Combine\code\crate branch crate-0-0-1 tip c2dd65a (0.0.1, tone test PASSED by the user, 41 tests); exe C:\HvCapture\crate-0-0-1-build\crate.exe. Yoga speed targets wait for him.
- Combine repo main LOCAL f363649 (schema 2-6, import, edits, undo, adapters), NOT pushed; superseded remote branches t2-api-types..-6 etc. need his named yes to delete.
- Next 0.0.2 item (approved, after 1.1.1 ships): change signal + role busy handler + live flag (DEV3 plan approved).

## Rules in force
- Nothing on the Yoga/Carbon; cargo only via C:\HvCapture\tools\with-build-slot.ps1; only --build-info on exes; no amends; Release Gate sole publisher; ask Strategy before publish.
- Budget hold until 12:00 29 Nov: only the 1.1.1 chain runs; all DEVs idle.
