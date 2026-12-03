"""HV-108 Vinyl mode mock-up: two 1200 Mk II-style turntables and a narrow gold
Vestax PCV-275-style 2-channel mixer, sized for the Yoga (1706 x 960 logical).
No logos or brand names, no BPM, clock or waveform. Planning sketch."""
import math
from fc import *

W, H = 1706, 960
d = Doc()
root = d.frame(0, 0, W, H, "HV-108 Vinyl mode", BG)

# --- thin top bar with the view selector -------------------------------------------
bar = d.frame(0, 0, W, 34, "top bar", PANEL, root)
d.text(bar, 14, 8, "HARVESTA", 13, BRIGHT, "Bold")
vx = W / 2 - 150
for i, (lab, on) in enumerate([("Essential", False), ("Extended", False), ("Vinyl", True)]):
    d.button(bar, vx + i * 104, 4, 98, 26, lab, fill=SELECT if on else PANEL2, color=ACCENT if on else TXT, size=11)
d.text(bar, W - 260, 9, "NFC reader: on   ·   Guests may DJ: on", 11, MUTED, width=246, align="right")

# --- palette --------------------------------------------------------------------------
PLINTH, PLINTH_EDGE = "#2b2b2e", "#3d3d42"
SILVER, SILVER_DK = "#a7a9ad", "#6f7175"
VINYL = "#0c0c0d"
GOLDP, GOLD_EDGE, GOLD_KNOB, GOLD_KNOB_DK = "#cfc29d", "#a99c75", "#bfae80", "#8e7f56"
INK, LINE_BLUE = "#3b3a36", "#8ea4bd"
DECK_W, MIX_W = 720, 214
TOP = 46
DH = H - TOP - 12


def ring_dots(parent, cx, cy, r, n, d_, fill):
    for k in range(n):
        a = 2 * math.pi * k / n
        d.dot(parent, cx + r * math.cos(a) - d_ / 2, cy + r * math.sin(a) - d_ / 2, d_, fill, "strobe")


def turntable(x, side, title, artist, label_col, loud, stickers, rpm45=False, pitch=0.0, arm_on=True):
    f = d.frame(x, TOP, DECK_W, DH, "turntable " + side, PLINTH, root, stroke=PLINTH_EDGE)
    # platter with strobe dots
    cx, cy, R = 312, DH / 2 + 10, 282
    d.dot(f, cx - R, cy - R, 2 * R, SILVER_DK, "platter rim")
    d.dot(f, cx - R + 4, cy - R + 4, 2 * R - 8, SILVER, "platter")
    ring_dots(f, cx, cy, R - 14, 90, 7, SILVER_DK)
    ring_dots(f, cx, cy, R - 28, 90, 6, "#8a8c90")
    # record: grooves lighter where the music is louder
    RR = R - 40
    d.dot(f, cx - RR, cy - RR, 2 * RR, VINYL, "record")
    n = len(loud)
    for i, v in enumerate(loud):
        r = RR - 8 - i * (RR - 98) / n
        g = int(14 + 46 * v)
        d.dot(f, cx - r, cy - r, 2 * r, "#%02x%02x%02x" % (g, g, g + 2), "groove band")
        r2 = r - (RR - 98) / n * 0.55
        d.dot(f, cx - r2, cy - r2, 2 * r2, VINYL, "groove gap")
    # label with cover art
    LR = 86
    d.dot(f, cx - LR, cy - LR, 2 * LR, label_col, "label (cover art)")
    d.dot(f, cx - LR + 10, cy - LR + 10, 2 * LR - 20, label_col, "label inner")
    d.text(f, cx - 70, cy - 56, title, 13, "#ffffff", "Bold", width=140, align="center")
    d.text(f, cx - 70, cy - 36, artist, 11, "#f2f2f2", width=140, align="center")
    d.text(f, cx - 70, cy + 22, "45 RPM" if rpm45 else "33⅓ RPM", 9, "#f2f2f2", width=140, align="center")
    d.dot(f, cx - 7, cy - 7, 14, "#d8d8d8", "spindle")
    # cue and loop stickers on the record edge
    for ang, col, txt in stickers:
        a = math.radians(ang)
        sx, sy = cx + (RR - 30) * math.cos(a), cy + (RR - 30) * math.sin(a)
        d.rect(f, sx - 15, sy - 9, 30, 18, col, "sticker " + txt, radius=2)
        d.text(f, sx - 15, sy - 6, txt, 9, "#101010", "Bold", width=30, align="center")
    # tonearm: base, pivot, arm tube, headshell and cartridge
    bx, by = 620, 110
    d.dot(f, bx - 52, by - 52, 104, "#1f1f22", "arm base", stroke="#4a4a50")
    d.dot(f, bx - 30, by - 30, 60, SILVER, "pivot")
    d.dot(f, bx - 12, by - 12, 24, "#2a2a2c", "pivot cap")
    d.rect(f, bx - 14, by - 92, 28, 40, SILVER_DK, "counterweight", radius=2)
    if arm_on:
        ex, ey = cx + 165, cy - 70
    else:
        ex, ey = bx + 30, by + 250
    d.line(f, [[bx, by], [bx - 6, by + 120], [ex, ey]], SILVER, "arm tube", 7)
    d.rect(f, ex - 22, ey - 6, 44, 30, "#1d1d1f", "headshell", radius=2, stroke=SILVER_DK)
    d.rect(f, ex - 11, ey + 2, 22, 22, "#c8262c", "cartridge", radius=2)
    d.rect(f, bx + 50, by + 150, 10, 110, "#1d1d1f", "arm rest", radius=2)
    # height dial, anti-skate (drawn only)
    d.dot(f, bx + 26, by + 64, 26, "#2f2f33", "anti-skate", stroke="#55555b")
    # start/stop, 33, 45, power/strobe dial, target light
    d.dot(f, 22, DH - 82, 56, "#333337", "power dial", stroke="#55555b")
    d.dot(f, 40, DH - 64, 20, "#d33a2a", "strobe lamp")
    d.button(f, 92, DH - 78, 92, 46, "START·STOP", fill="#3a3a3f", color=BRIGHT, stroke="#57575d", size=10)
    d.button(f, 194, DH - 72, 48, 34, "33", fill=SELECT if not rpm45 else "#3a3a3f", color=ACCENT if not rpm45 else TXT, stroke="#57575d", size=11)
    d.button(f, 248, DH - 72, 48, 34, "45", fill=SELECT if rpm45 else "#3a3a3f", color=ACCENT if rpm45 else TXT, stroke="#57575d", size=11)
    d.rect(f, 18, 20, 18, 40, "#38383c", "target light", radius=2)
    d.dot(f, 20, 22, 14, "#f0f0e6", "target lamp")
    # pitch fader with +/-8 scale
    px, py, ph = 652, 400, 300
    d.rect(f, px - 4, py, 8, ph, "#111113", "pitch slot", radius=2)
    for k in range(9):
        yy = py + k * ph / 8
        d.rect(f, px + 12, yy, 14, 1, "#76767c", "tick")
        d.text(f, px + 28, yy - 6, ["+8", "+6", "+4", "+2", "0", "-2", "-4", "-6", "-8"][k], 9, "#9a9aa0", width=28, align="left")
    d.rect(f, px - 4, py + ph / 2 - 1, 22, 2, "#5ad16a", "zero mark")
    knob_y = py + ph / 2 - pitch / 8 * ph / 2
    d.rect(f, px - 18, knob_y - 12, 36, 24, "#cfcfd4", "pitch knob", radius=2, stroke="#7a7a80")
    d.rect(f, px - 18, knob_y - 1, 36, 2, "#333", "pitch line")
    d.text(f, px - 40, py + ph + 12, "PITCH ADJ.", 9, "#9a9aa0", width=80, align="center")
    d.text(f, 12, DH - 22, side, 12, GOLD, "Bold")
    return f


def gold_knob(parent, x, y, dia, value, label):
    d.dot(parent, x, y, dia, GOLD_KNOB_DK, "knob skirt")
    d.dot(parent, x + 3, y + 3, dia - 6, GOLD_KNOB, "knob")
    a = -math.pi * 1.25 + value * math.pi * 1.5
    c = x + dia / 2
    d.line(parent, [[c, y + dia / 2], [c + (dia / 2 - 5) * math.cos(a), y + dia / 2 + (dia / 2 - 5) * math.sin(a)]], INK, "pointer", 2)
    d.text(parent, x - 14, y + dia + 1, label, 8, INK, "Bold", width=dia + 28, align="center")


def mixer(x):
    f = d.frame(x, TOP, MIX_W, DH, "mixer (Vestax PCV-275 style, gold)", GOLDP, root, stroke=GOLD_EDGE)
    # meters window: MASTER and CUE
    m = d.frame(54, 14, 106, 120, "meters", "#151515", f, radius=2)
    for col, lab in ((14, "MASTER"), (62, "CUE")):
        d.text(m, col - 8, 4, lab, 7, "#d0d0d0", "Bold", width=46, align="center")
        for k in range(12):
            lit = k >= 4
            colr = ("#e03a2c" if k < 3 else "#e8c23a" if k < 5 else "#3fcf5a")
            for j in range(2):
                d.dot(m, col + j * 12, 18 + k * 8, 6, colr if lit else "#2a2a2a", "led")
    # channel strips
    for ci, cx0 in enumerate((8, 112)):
        d.rect(f, cx0, 144, 94, 1, LINE_BLUE, "strip line")
        d.text(f, cx0, 148, "PGM %d" % (ci + 1), 9, INK, "Bold", width=94, align="center")
        for k, (lab, val) in enumerate((("TRIM", 0.62), ("HI", 0.5), ("MID", 0.5), ("LO", 0.55))):
            gold_knob(f, cx0 + 25, 166 + k * 66, 44, val, lab)
        d.text(f, cx0 + 6, 434, "CUE", 8, INK, "Bold", width=40)
        d.rect(f, cx0 + 40, 430, 26, 14, "#e9e3cf", "cue switch", radius=2, stroke=GOLD_EDGE)
        d.rect(f, cx0 + (52 if ci == 0 else 42), 431, 12, 12, "#5a5a5a", "cue lever", radius=2)
        d.dot(f, cx0 + 72, 432, 10, "#3fcf5a", "signal")
        d.text(f, cx0 + 58, 444, "SIGNAL", 7, INK, width=40, align="center")
        # level fader
        fx, fy, fh = cx0 + 47, 472, 190
        d.rect(f, fx - 3, fy, 6, fh, "#2a2a2a", "fader slot", radius=2)
        for k in range(11):
            d.rect(f, fx - 26, fy + k * fh / 10, 16, 1, INK, "tick")
            d.text(f, fx - 44, fy + k * fh / 10 - 5, str(10 - k), 7, INK, width=14, align="right")
        lv = 0.85 if ci == 0 else 0.55
        d.rect(f, fx - 16, fy + (1 - lv) * fh - 10, 32, 20, "#ece6d2", "fader cap", radius=2, stroke="#8a8068")
        d.text(f, cx0, fy - 16, "LEVEL", 8, INK, "Bold", width=94, align="center")
    # master and monitor
    d.rect(f, 8, 690, MIX_W - 16, 1, LINE_BLUE, "line")
    gold_knob(f, 20, 700, 40, 0.7, "MASTER")
    d.rect(f, 82, 708, 34, 18, "#2a2a2a", "split cue", radius=2)
    d.text(f, 74, 728, "SPLIT CUE", 7, INK, "Bold", width=50, align="center")
    gold_knob(f, 130, 700, 40, 0.5, "PHONES")
    d.dot(f, 176, 740, 24, "#9a9a9a", "phones jack", stroke="#555")
    # crossfader
    d.rect(f, 8, 770, MIX_W - 16, 1, LINE_BLUE, "line")
    d.text(f, 14, 800, "◀ 1", 12, LINE_BLUE, "Bold")
    d.text(f, MIX_W - 44, 800, "2 ▶", 12, LINE_BLUE, "Bold")
    d.rect(f, 50, 808, MIX_W - 100, 6, "#2a2a2a", "xfader slot", radius=2)
    d.rect(f, MIX_W / 2 - 12, 796, 24, 30, "#ece6d2", "xfader cap", radius=2, stroke="#8a8068")
    return f


loudA = [0.25, 0.6, 0.85, 0.8, 0.4, 0.9, 0.95, 0.7, 0.3, 0.85, 0.9, 0.6, 0.2, 0.75, 0.9, 0.5]
loudB = [0.2, 0.3, 0.7, 0.75, 0.8, 0.5, 0.9, 0.9, 0.85, 0.4, 0.7, 0.8, 0.95, 0.6, 0.3, 0.15]
turntable(12, "DECK 1", "Track title", "Artist", "#c0392b", loudA,
          [(-60, "#ffd23c", "CUE1"), (20, "#5ad16a", "LOOP"), (150, "#ffd23c", "CUE2")], pitch=1.5)
mixer(12 + DECK_W + 12)
turntable(12 + DECK_W + 12 + MIX_W + 12, "DECK 2", "Next record", "Artist", "#1f6fb2", loudB,
          [(200, "#ffd23c", "CUE1"), (300, "#5ad16a", "LOOP")], rpm45=True, pitch=-0.8, arm_on=False)

d.text(None, 0, H + 14, "HV-108 Vinyl mode (Harvesta 1.1): two 1200 Mk II-style turntables with a narrow gold 2-channel mixer in the Vestax PCV-275 style. "
       "Grooves get lighter where the music is louder; cue and loop stickers sit on the record; the label is the cover art. No logos, BPM, clock or waveform. Planning sketch.",
       13, TXT, "Medium", width=W)
d.save("hv108-vinyl-mode.json")
