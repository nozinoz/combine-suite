# Setup and guide: visual brief (from MWBlite)

The user, 17 Nov 2026, verbatim: "the installer and the guide are a bit average looking. and very text heavy. i spent a little time with MWBlite fixing the installer, visually, can we look at that for reference."

References (read-only; MWBlite is the user's separate project, C:\Claude\MWBLite):
- installer/Theme.xml (layout), installer/Assets/banner.png (banner), installer/Theme.wxl (wording);
- docs/settings-window.png, docs/settings-dark.png (in-app settings look).
Harvesta today: C:\HvCapture\hv149-shots\01-welcome.png to 14-mixer-cue-on-3-4.png.

## What MWBlite does well

1. **A banner at the top.** It's a full-width gradient with the logo, the product name in large semibold type, and a one-line tagline. It sets the tone before any text.
2. **One big heading per page** (26 px, semibold), then **one short grey line**. That's it. No paragraphs.
3. **Few controls per page.** Two or three at most, aligned on one left margin (28 px).
4. **Buttons bottom-right.** The primary action comes first, filled; Cancel or Back are plain. They're always in the same place.
5. **Cards in settings.** Each row is a rounded card: an icon on the left, a title, a one-line description in grey, and the control on the right (a toggle, a button or a choice). Related cards are grouped under a small section heading.
6. **Visual choices, not text choices.** Layouts are picked by clicking tiles with an icon and a status dot ("Connected", "This PC"), not by reading a list.
7. **A left navigation list with icons,** not a wrapping row of tabs.
8. **Plain, short wording.** "One keyboard and mouse for all your PCs."

## What Harvesta's guide does today (from the screenshots)

- A small floating box on top of the decks, with the decks showing around it.
- 12 text tabs that wrap onto two lines, plus a colour legend in words ("Green: done. Grey: skipped ...").
- Pages open with paragraphs: Welcome alone has about 90 words.
- Choices are radio buttons with long labels; warnings are long orange sentences.
- The buttons (Back, Skip, Next, Close) are small, unordered and look the same.
- There's no image, logo or icon anywhere.

## The brief for Harvesta (dark theme, Harvesta's tokens from specs/design-system-note.md)

**Installer (setup.rs)**
- A Harvesta banner: the lockup (reference/release-page/harvesta-lockup-600-dark.png) on a dark gradient, plus a tagline ("DJ software for your laptop and your gear").
- Each page: a big heading, one grey line, at most three controls. Buttons bottom-right, with the primary filled in Harvesta's accent colour.
- Pages: Welcome (Install button), Options (folder, if asked), Progress (a bar and one line), Done (Start Harvesta).

**Guide (ui_rig.rs and the guide pages)**
- A larger, centred window that dims the app behind it, so the decks aren't competing.
- A left step list: an icon per step and a status dot (done, skipped, needs attention). No colour legend text.
- Each page: a big title, one grey line, then cards (an icon, a title, one line, the control on the right).
  - **Music:** folder cards with "Add folder".
  - **Your gear:** tick-box tiles with an icon each (the user's tick-box request).
  - **Sound card:** a tile per card found, with a "Recommended" badge and an outputs count.
  - **Mixer:** two big tiles, "Harvesta's mixer" and "Outside DJ mixer", each with a small diagram.
  - **Test tones:** a button per output, on a picture of the outputs.
  - **Controllers:** a tile per device found, with a status dot.
- Longer explanations go behind a "More about this" link, not in the page.
- Warnings are one short line with an icon, plus the action button.
- A bottom bar: Back and Skip on the left, the primary Next on the right; the same place on every page.
- Welcome: the logo, one sentence, three icon bullets (music, sound, controllers), and a big Start button, with "Skip, set up later" as a plain link.
- Summary: a card per area with a tick, and "Change" links.

**Wording rule:** each page's text is at most about 25 words before the controls. Everything else goes behind "More about this".

**Done when:** the user looks at the new screenshots and says it's no longer "average" or "text heavy". The hardware-agnostic wording (HV-148) and every function of HV-149 stay unchanged.

## Installer: agreed with the user, 17 Nov

The user: "for the installer, we can use the harvest colour scheme in place. but the placement, spacing and design elements etc are the way to go". After I replayed the layout below: "yes, that matches. proceed."

- **Colours:** Harvesta's own. A dark background; Harvesta's accent for the primary button and the progress bar; a Harvesta-coloured gradient banner (not MWBlite's blue).
- **Window:** compact and fixed, about 560 × 400, scaled with Windows text size.
- **Banner:** across the top, about a quarter of the height. The Harvesta logo, "Harvesta PRO" in large bold type, and one tagline (for example "DJ software for your laptop and your gear").
- **Margin:** one left margin, about 28 px, for everything below the banner.
- **Each page:** one big semibold heading, one short grey line, then at most three controls.
- **Buttons:** bottom-right, always in the same place. The primary is filled with Harvesta's accent; Cancel and Back are plain, to its right.
- **Pages:**
  - Welcome: heading, one line, an "I agree" licence tick, and Install.
  - Options (only if opened): the install folder with Browse.
  - Progress: heading, one status line, a thin bar.
  - Done: heading, one line, and Start Harvesta.
  - Uninstall: the same look.
- **Type:** Harvesta's own fonts, used the way MWBlite uses its fonts.
- **MWBlite:** no files or assets copied; only the layout idea.
