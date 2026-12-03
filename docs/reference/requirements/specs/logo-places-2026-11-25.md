# Where the candidate shows a logo, mark or icon (and what the new pack fills)

Written 25 Nov 2026 by DEV2 for Strategy and Packaging; **updated the same day for the user's square re-export (13:44-13:45, "resized")**. Reading only: code at origin/v1.1-candidate-stage edd3de7d; no asset or code changed, nothing built. Paths are in the code repo (`app/...`) unless stated. The earlier 297 x 234 / 595 x 469 / 149 x 117 files are obsolete and are gone from the pack; sizes below were read from the files' headers.

## The pack today (reference\brand\pack, the user's, not touched)

Every mark file is **square RGBA PNG**, in two colours: `Artboard-1*` = black mark, `Artboard-1-copy*` = white mark, both on transparent.

| Folder | Pixels | Black file | White file |
|---|---|---|---|
| 0.1x | 28 x 28 | Artboard-1@0.1x.png | Artboard-1-copy@0.1x.png |
| 0.2x | 55 x 55 | Artboard-1@0.2x.png | Artboard-1-copy@0.2x.png |
| 0.3x | 83 x 83 | Artboard-1@0.3x.png | Artboard-1-copy@0.3x.png |
| 0.4x | 110 x 110 | Artboard-1@0.4x.png | Artboard-1-copy@0.4x.png |
| 0.5x | 138 x 138 | Artboard-1@0.5x.png | Artboard-1-copy@0.5x.png |
| 1x | 275 x 275 | Artboard-1.png | Artboard-1-copy.png |
| 2x | 550 x 550 | Artboard-1@2x.png | Artboard-1-copy@2x.png |
| background | 1376 x 768 JPEG | harvesta-background-1376x768.jpg (453184 bytes, byte-identical to the splash background the code embeds; test at splash.rs:708 pins it) | |
| sources | | logo.vectorcraft (mark), COMBINE-HARVESTA.vectorcraft (lockup) | |

**The squares fit the code's square boxes: the aspect-ratio code change I listed before is NOT needed.**

## What the candidate uses today (all in `app/assets`)

| Asset | Pixels, format | Used by |
|---|---|---|
| harvesta.ico | 7 frames: 16, 24, 32, 48, 64, 128, 256 | exe resource (build.rs:56-77) |
| harvesta-icon-256.png | 256 x 256 RGBA | window and taskbar icon |
| harvesta-mark-white-256.png | 256 x 256 RGBA, white | splash mark, top bar, About, first run, setup, rig guide (same file everywhere, scaled by the code) |
| splash\splash-1x.png / splash-2x.png | 1376 x 768 / 2752 x 1536 RGB | splash picture (HV-186 lockup image), installer banner |
| splash\background-1376x768.jpg | 1376 x 768 JPEG | splash background |
| fonts\helvetica-light.ttf | font | the wordmark "HARVESTA" is drawn as text by `logo.rs` |

## The table: every place, which pack file fits AS IS, what is still missing

"As is" = the user's file used without any edit (drawn scaled by the app or the OS is fine). Swapping which file the code embeds is a one-line change to a path (a code change, not an asset edit).

| # | Place | file:line | Today | Pack file that fits AS IS | Still missing (exact pixels) |
|---|---|---|---|---|---|
| 1 | Exe icon (Explorer, Start menu, taskbar group, Alt-Tab) | build.rs:56-77 (`1 ICON harvesta.ico`) | .ico, 16-256 | **None.** An .ico frame must be an exact size and at most 256; 275 and 550 cannot be a frame, and 28/55/83 are not icon sizes | PNGs or a ready .ico at **16, 24, 32, 48, 64, 128, 256** (128 is in today's file; the user listed 16, 24, 32, 48, 64, 256; 128 optional). The pack's 28 x 28 is not 24 or 32 |
| 2 | Setup and uninstaller exe icon | same exe, same resource | .ico | none (as 1) | as 1 |
| 3 | Window and taskbar icon while running | main.rs:416 (`with_icon(from_png_bytes(...))`) | 256 x 256 PNG | **Yes: 1x 275 x 275** (either colour; the OS scales; any square PNG is accepted). 2x 550 x 550 also fits | nothing strictly. Optional exact **256 x 256** if the user wants no scaling |
| 4 | Setup window icon | setup.rs:50 (same call) | same | **Yes: 1x 275 x 275** | none |
| 5 | Start-menu and desktop shortcut | install.rs:892 (`IconLocation = '<exe>,0'`) | the exe's icon | follows 1 | follows 1 |
| 6 | Apps and Features entry | install.rs:855 (`DisplayIcon = '<exe>,0'`) | the exe's icon | follows 1 | follows 1 |
| 7 | Splash: the mark | splash.rs:375-378 `draw_mark(px(34), px(40), px(84))`; bitmap built at splash.rs:430-440 (resizes to `size x size`, Lanczos) | white 256 square | **Yes: white 1x 275 x 275** (84 logical px = 168 px at 200 %, so 275 is enough and never upscaled; white 2x 550 also fits). Square box: no aspect change needed | none |
| 8 | Splash: the full COMBINE / HARVESTA lockup picture | splash.rs:28-29 `ART_1X`, `ART_2X` (HV-186; sha256s in splash.rs:23-27) | splash-1x 1376 x 768, splash-2x 2752 x 1536 (RGB) | **None.** The pack has the background and the mark but no lockup picture | **1376 x 768 and 2752 x 1536 PNG** of the lockup (source COMBINE-HARVESTA.vectorcraft is in the pack), or the user's word that the splash is the background + mark + wordmark text only |
| 9 | Splash: the background | splash.rs:36 `BACKGROUND`; test splash.rs:708 | 1376 x 768 JPEG | **Yes: the pack's background, already the same bytes** | none |
| 10 | Splash: the plain fallback (art missing) | splash.rs:343, 375-382 | text "HARVESTA", mark as 7, "DJ software" | as 7 | none |
| 11 | Top bar, left | ui_master.rs:412-413; texture at ui_master.rs:1389-1397 (`logo_texture`, one texture from the 256 square, linear mipmaps) | white 256 | **Yes: white 1x 275 x 275** (box about 20 px; downscaled with mipmaps) | none |
| 12 | About box | ui_master.rs:1327-1328 (64 x 64) | same texture | **Yes: white 1x 275** (or 0.3x 83 x 83, nearly 1:1 at 100 %) | none |
| 13 | First-run guide (HV-085), top | ui_firstrun.rs:195 (64 x 64) | same | **Yes: white 1x 275** | none |
| 14 | Rig guide header | ui_rig.rs:449 (26 x 26) | same | **Yes: white 1x 275** | none |
| 15 | Installer wizard: header mark and wordmark | setup.rs:300-303 (56 x 56 mark, then LOGO_TEXT at 30 px) | same | **Yes: white 1x 275** (or 0.2x 55 x 55, 1:1) | none |
| 16 | Installer wizard: banner strip | splash.rs:31-34 `BANNER_CROP_1X = (0, 289, 1376, 246)`, scaled to 560 x 100 | a crop of the splash art (8) | **None** (cut from the lockup picture) | follows 8: the lockup at 1376 x 768 and 2752 x 1536 gives the banner with no separate file; or a ready banner **560 x 100 and 1120 x 200** if the user prefers to draw it |
| 17 | Uninstall window, update dialog, Settings, other windows | no image of their own; the window icon | item 3 | follows 3 | none |
| 18 | Update notes / release notes | text only, no image found | none | n/a | none |
| 19 | Guest page (HV-170) | no code at this tip | none | when built: the white or black 1x 275 as the page mark | **favicon 32 x 32 and 180 x 180** (the pack's 28 x 28 is not 32; nothing at 180) |
| 20 | Favicon | none at this tip | none | none | as 19 |
| 21 | Crash, health, handover files | text only | none | n/a | none |
| 22 | Test pictures (app/shots, reference\visual) | old screens, not shipped | various | n/a | refresh after the change (our job, not the user's) |

## Summary

**Fits as is (no new export):** items 3, 4, 7, 9, 10, 11, 12, 13, 14, 15, 17 (window icon 275 x 275; the white 1x 275 x 275 for every in-app mark; the background already in place). The square-box code change is not needed: the code draws the mark in square boxes and the files are square. What the code does need is a path swap from `harvesta-mark-white-256.png` and `harvesta-icon-256.png` to the chosen pack files (for example a copy placed unchanged in `app/assets`, with a test pinning the sha256, as splash.rs:708 does for the background).

**Still missing, to ask the user once:**
1. **Windows icon frames, exact squares: 16, 24, 32, 48, 64, 128, 256** (PNG exports or a finished .ico). Items 1, 2, 5, 6. The pack's sizes (28, 55, 83, 110, 138, 275, 550) do not include any of them, and 275 and 550 are over the .ico's 256 limit.
2. **Splash lockup: 1376 x 768 and 2752 x 1536 PNG** (items 8, 16), or the decision that the splash uses the mark and background only.
3. **Installer banner** (optional, only if not cut from the lockup): 560 x 100 and 1120 x 200.
4. **Wordmark decision:** "HARVESTA" stays as text in Helvetica Light (today, logo.rs:6-16, the pack has no wordmark), or an image.
5. **Later, HV-170:** favicon **32 x 32 and 180 x 180**.
6. Optional: an exact **256 x 256** window icon (items 3, 4), only if the user does not want the OS to scale the 275.

## Not checked

Nothing was run or looked at on screen; the pictures were not opened. Pixel sizes come from the PNG and JPEG headers read on 25 Nov. Items 17 to 21 are "none found" from a text search of app/src, tools and build.rs at edd3de7d. Whether a 275 x 275 mark looks right as a window icon at 16-32 px (a thin mark at small sizes) needs a look at the real size; that is a reason the user may want hand-sized frames in 1.

---

## Addendum (25 Nov, later): "the new logo is the COMBINE logo; the old Harvesta logo is removed; use the new one everywhere"

Read at v1.1-candidate-stage edd3de7d plus the work on branch v1.1-logo-icons (DEV2). Nothing of the user's was edited, moved or deleted.

**What the two marks are** (looked at, not just sized): the OLD Harvesta mark is a vinyl record with a magnifier and rising bars (the user's harvesta-mark-black/white-*.png and the lockup "HARVESTA PRO"). The NEW mark is a rectangle with three horizontal bars (pack 0.1x-2x).

**STATUS (25 Nov, later): STOPPED for 1.1.** User: "you can wait for the next version. i think i still have some work to do to give you a complete design pack." No logo or icon change is in the 1.1 candidate. The trial work exists only as local branch v1.1-logo-icons (tip ae80c339, one commit, never pushed, never merged, not built; its full suite was stopped before it finished, so it has no counts). Kept as a starting point for the next version.

**Decisions for the next version** (user, 25 Nov): the three-bar mark IS the COMBINE logo; it replaces the old Harvesta mark in every place; mechanical resizing is allowed for the icon sizes (plain Lanczos down-scaling of his files, no redraw, no recolour, no crop); his files in reference/brand/pack stay untouched; the HARVESTA name stays as text.

**What the trial branch did, as the plan for the next version** (every place takes the new three-bar mark; code path swap, no asset edited): exe and Setup icon resource (harvesta.ico, mechanically scaled by tools/make-icons.py), window / taskbar / title-bar icon (harvesta-icon-256.png, scaled from his 275), shortcut and Apps-and-Features entry (they take the exe's icon), in-app header, About, first run, rig guide, installer wizard header, splash mark (his white 1x 275 unchanged), update dialog (uses the window icon). **Pending, no code at this tip:** guest page HV-170 and its favicon (32 and 180 still missing). Docs shipped with the app: none carry an image; CHANGELOG.md:296 only mentions the old mark as history (left alone).

**SPLASH pictures (splash-1x.png 1376 x 768, splash-2x.png 2752 x 1536): do they show the old Harvesta mark? NO.** Looked at both. They show the word COMBINE in a large outline face, a rule under it, and "HARVESTA" in thin spaced capitals, centred on the dark background. No vinyl, no magnifier, no bars, no three-bar mark. The 2x is the same composition as the 1x (mean pixel difference 0.37 of 255 after scaling down). Evidence (copies, originals untouched): C:\Users\nosta\AppData\Local\Temp\claude\e5668e0a55084469\da768482-26f9-4bb2-95ee-4cd09b685184\scratchpad\splash1x-centre-crop.png and splash2x-centre-crop.png. So the splash lockup is already the COMBINE lockup; a new export is **not** needed for the old-mark reason. (The three-bar mark itself does not appear in these pictures; the plain splash fallback and the 84 px mark on the code-drawn splash use it.)

**Lockup or mark images in the repo that are now OLD and not referenced by the build** (all the user's or earlier files; listed, left in place, deleting needs his named yes):
- reference/brand/pack/harvesta-lockup-600.png and harvesta-lockup-600-dark.png (old mark + "HARVESTA PRO": wrong now)
- reference/brand/pack/harvesta-mark-black-64/256/1024.png, harvesta-mark-white-64/256/1024.png, harvesta-mark-black.svg, harvesta-mark-white.svg (old mark)
- reference/brand/pack/harvesta-icon-256.png and harvesta.ico (old; the build's own copies in app/assets are regenerated)
- reference/brand/pack/compare-gemini-vs-redraw.png, reference/brand/gemini001.jpg, gemini002.jpg, gemini-prompt.md, make_brand.py (the old mark's design history)
- app/assets/harvesta-mark-white-256.png: removed from the working tree on the branch (the app's own copy of the old mark; stays in git history)

Still referenced and fine: reference/brand/pack/background/harvesta-background-1376x768.jpg (splash background), the splash-1x/2x lockup pictures.

**Cost:** the extra places add nothing: they were already in the table (all use one embedded file or the exe icon). No change to the estimate.

### Checklist for the user's design pack (place, size, format, light or dark)

Light/dark = the surface the mark sits on: **dark** = the mark is WHITE on transparent; **light** = the mark is BLACK on transparent. "Have" = already in the pack (square PNG, 28 / 55 / 83 / 110 / 138 / 275 / 550 px, both colours). Mechanical down-scaling from those is allowed, so "need exact" only matters where a format forces a size.

| Place | Size and format needed | Surface | Have / still to supply |
|---|---|---|---|
| Exe icon, Setup, uninstaller (Explorer, installer lists) | .ico frames 16, 24, 32, 48, 64, 128, 256, PNG-compressed | mostly light (Explorer, lists), also dark (Start menu, taskbar pins) | Scaled from his 28/55/83/275 by the script (16, 24 from 28; 32, 48 from 55; 64 from 83; 128, 256 from 275). **Decision needed:** which colour for the .ico, or two icons |
| Window, title bar, taskbar (running) | one square PNG 256 x 256 | dark | white 275, scaled (or his own exact 256 white) |
| Start-menu / desktop shortcut, Apps and Features | the exe's icon | both | follows the .ico |
| In-app header (top bar) | white PNG, drawn about 20 px | dark | white 1x 275 unchanged (have) |
| About box, first-run guide | white PNG, drawn 64 px (150 % screen: 96 px; 200 %: 128 px) | dark | white 1x 275 (have) |
| Rig guide header | white PNG, drawn 26 px | dark | white 1x 275 (have) |
| Installer wizard header mark | white PNG, drawn 56 px | dark | white 1x 275 (have) |
| Installer banner (560 x 100, 1120 x 200 for high DPI) | PNG, or cut from the splash lockup (today) | dark | cut from splash-1x/2x (no mark in them); optional own export |
| Splash: mark on the plain fallback | white PNG, drawn 84 px (168 px at 200 %) | dark | white 1x 275 (have) |
| Splash picture | 1376 x 768 and 2752 x 1536 PNG, the COMBINE lockup | dark | have (splash-1x/2x: COMBINE outline word + rule + HARVESTA, no old mark) |
| Splash background | 1376 x 768 JPEG | dark | have (identical to the pack's background) |
| Guest page HV-170 (not built) | mark white or black ~64 px; favicon 32 x 32 and 180 x 180 (square) | page background not decided | favicon sizes missing |
| Update dialog and other windows | the window icon | dark | follows the window icon |
| Wordmark | "HARVESTA" text, Helvetica Light (logo.rs:6-16) | dark | stays as text (decided) |

**Old files, not referenced by the next version, left in place until the user says delete:** the list above (old lockups "HARVESTA PRO", old mark PNGs and SVGs, old icon and .ico, the gemini files, make_brand.py).
