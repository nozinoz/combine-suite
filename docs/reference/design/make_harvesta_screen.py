"""Harvesta 2 screen, built on Harvesta 1's own look (rc.41 Extended layout, 1920x1080):
deck A has its advanced panel on the new TRELLIS tab; deck D has an overlay (TRELLIS lit in its
stripe); B and C have none. Tokens come from fc.py (Harvesta's widgets.rs / ui_deck.rs values).

python make_harvesta_screen.py -> harvesta-screen.json
"""
import math
from fc import *

d = Doc()
SW, SH = 1920, 1080
root = d.frame(0, 0, SW, SH, "Harvesta 2", BG)

# ---------- header bar ----------
hb = d.frame(0, 0, SW, 36, "header", "#1a1a1a", root)
d.text(hb, 14, 8, "HARVESTA", 15, BRIGHT, "Bold")
d.text(hb, 98, 8, "PRO", 15, TXT)
d.text(hb, 136, 12, "v2.0", 10, MUTED)
d.text(hb, 800, 4, "CPU", 9, MUTED)
d.rect(hb, 846, 13, 210, 8, "#2a2a2a", "cpu bar")
d.rect(hb, 846, 13, 60, 8, "#6a6a6a", "cpu load")
d.text(hb, 1088, 9, "9:47 PM", 14, BRIGHT)
dd = d.frame(1566, 6, 104, 24, "layout", PANEL2, hb, stroke=LINE)
d.text(dd, 8, 4, "Extended  ▾", 12, TXT)

# ---------- global row ----------
g = d.frame(0, 38, SW, 82, "global", PANEL, root)
d.rect(g, 0, 0, 28, 82, "#1f1f1f", "fx tab")
d.text(g, 7, 30, "FX", 10, TXT)
d.text(g, 44, 6, "FX 1   DELAY", 10, MUTED)
d.knob(g, 46, 26, 30, 0.5, TXT)
d.text(g, 40, 62, "DRY/WET", 9, MUTED)
for i, lb in enumerate(["FILTER", "FEEDB", "RATE"]):
    d.knob(g, 120 + i * 70, 26, 30, 0.35 + i * 0.15, TXT)
    d.text(g, 112 + i * 70, 62, lb, 9, MUTED, width=46, align="center")
clock = d.frame(838, 0, 246, 82, "master clock", "#1e1e1e", g, stroke=LINE)
d.button(clock, 8, 6, 40, 15, "SNAP", fill=ACCENT, color="#000000", stroke=ACCENT, size=9)
d.text(clock, 10, 28, "QUANT", 10, ACCENT)
d.text(clock, 12, 56, "LINK", 9, MUTED)
d.text(clock, 82, 20, "124.00", 20, BRIGHT)
d.button(clock, 64, 56, 58, 18, "AUTO", fill=ACCENT, color="#000000", stroke=ACCENT, size=11)
d.button(clock, 126, 56, 58, 18, "MASTER", fill=ACCENT, color="#000000", stroke=ACCENT, size=11)
d.knob(clock, 198, 6, 30, 0.6, TXT)
d.text(clock, 196, 40, "MAIN", 9, TXT, width=34, align="center")
d.text(clock, 190, 58, "LIMITER", 9, FILTER, width=48, align="center")
d.text(g, 1468, 6, "AUDIO  RECORDER", 9, TXT)
d.rect(g, 1550, 14, 278, 22, "#121212", "rec display")
d.text(g, 1660, 18, "Not Rec.", 11, TXT)
d.rect(g, SW - 28, 0, 28, 82, "#1f1f1f", "fx tab r")
d.text(g, SW - 21, 30, "FX", 10, TXT)


# ---------- a deck ----------
def deck(x, y, w, h, letter, title, artist, remain, elapsed, bpm, pitch, seed, mode):
    """mode: 'none' | 'overlay' (TRELLIS lit in the stripe) | 'open' (advanced panel on the TRELLIS tab)"""
    D = d.frame(x, y, w, h, "Deck " + letter, PANEL, root)
    # header
    cov = d.rect(D, 14, 8, 56, 56, "#2a2a2a", "cover")
    d.dot(D, 32, 26, 20, "#1c1c1c", "cover disc")
    d.text(D, 82, 10, title, 17, BRIGHT)
    d.text(D, 82, 31, artist, 16, TXT)
    d.text(D, w - 260, 9, remain, 20, BRIGHT, width=80, align="right")
    d.text(D, w - 260, 34, elapsed, 16, TXT, width=80, align="right")
    d.text(D, w - 166, 9, bpm, 20, BRIGHT, width=80, align="right")
    d.text(D, w - 166, 34, pitch, 16, TXT, width=80, align="right")
    d.text(D, w - 52, 0, letter, 35, GOLD)
    # stripe
    st = d.frame(0, 76, w - 60, 22, "stripe", ROW, D)
    d.button(st, 6, 2, 46, 18, "SYNC", fill=ROW, color=TXT, stroke=ROW, size=13)
    d.button(st, 58, 2, 62, 18, "MASTER", fill=ROW, color=TXT, stroke=ROW, size=13)
    if mode in ("overlay", "open"):
        d.rect(st, 128, 1, 76, 20, FILTER, "trellis glow", opacity=0.20)
        d.button(st, 130, 2, 72, 18, "TRELLIS", fill="#2b1f10", color=FILTER, stroke=FILTER, size=12)
    for t in (0.33, 0.5, 0.67):
        d.rect(st, (w - 60) * t, 7, 1, 8, MUTED, "tick")
    d.text(st, w - 150, 2, "◀I", 13, TXT)
    d.text(st, w - 100, 2, "I▶", 13, TXT)
    # waveform and overview
    wy, wh = 98, 92
    d.rect(D, 0, wy, w - 60, wh, WAVE_BG, "wave bg")
    if seed is not None:
        n = 90
        for i in range(n):
            t = i / n
            if t < 0.42:
                continue
            a = (0.35 + 0.65 * abs(math.sin(i * 0.9 + seed))) * (0.55 + 0.45 * math.sin(t * 7 + seed))
            bh = max(3, abs(a) * wh * 0.8)
            col = WAVE if i % 3 else WAVE_HI
            d.rect(D, 14 + t * (w - 88), wy + (wh - bh) / 2, 3, bh, col, "wave")
        d.rect(D, 14 + 0.42 * (w - 88), wy, 2, wh, REC, "playhead")
        ov = d.rect(D, 40, wy + wh + 6, w - 130, 18, "#2a1416", "overview")
        for i in range(70):
            hh = 4 + 10 * abs(math.sin(i * 1.3 + seed))
            d.rect(D, 40 + i * (w - 130) / 70, wy + wh + 15 - hh / 2, 3, hh, "#b8303a", "ov")
    else:
        d.rect(D, 14 + 0.42 * (w - 88), wy, 2, wh, REC, "playhead")
    # tempo fader
    d.rect(D, w - 40, 98, 4, 120, "#2a2a2a", "tempo track")
    d.rect(D, w - 55, 150, 33, 13, "#5a5a5a", "tempo handle", radius=1)
    # transport row
    ty = 228
    tr = d.frame(0, ty, w - 60, 33, "transport", ROW, D)
    d.text(tr, 22, 7, "▶", 15, TXT)
    bx = 56
    for lb in ["CUE", "CUP", "FLX", "REV"]:
        d.text(tr, bx, 7, lb, 15, DECK_TEXT)
        bx += 46
    bx += 6
    d.text(tr, bx, 7, "<", 15, DECK_TEXT); bx += 22
    for lb in ["1/8", "1/4", "1/2", "1", "2", "4", "8", "16", "32", "64"]:
        if lb == "4":
            d.rect(tr, bx - 8, 1, 38, 31, "#333333", "sel")
        d.text(tr, bx, 7, lb, 15, BRIGHT if lb == "4" else DECK_TEXT)
        bx += 40
    d.text(tr, bx, 7, ">", 15, DECK_TEXT); bx += 30
    d.text(tr, bx, 7, "IN", 15, DECK_TEXT); bx += 34
    d.text(tr, bx, 7, "OUT", 15, DECK_TEXT)
    # advanced panel row and the tab column
    ay = 268
    tabs = ["MOVE", "CUE", "GRID", "TRELLIS"]
    lit = "TRELLIS" if mode == "open" else "CUE"
    for i, tb in enumerate(tabs):
        col = (FILTER if tb == "TRELLIS" else "#000000") if tb == lit else (FILTER if tb == "TRELLIS" and mode == "overlay" else TXT)
        if tb == lit:
            d.rect(D, w - 58, ay - 2 + i * 13, 50, 12, FILTER if tb == "TRELLIS" else TXT, "tab bg")
            col = "#000000"
        d.text(D, w - 58, ay - 3 + i * 13, tb, 9, col, width=50, align="center")
    if mode == "open":
        tp = d.frame(0, ay - 4, w - 62, 56, "trellis panel", ROW, D)
        r = d.button(tp, 8, 4, 64, 22, "● REC", fill="#2a1516", color=REC, stroke=REC, size=12)
        d.button(tp, 76, 4, 54, 22, "UNDO", size=12)
        d.button(tp, 134, 4, 50, 22, "CLR", size=12)
        d.text(tp, 196, 2, "SLOT", 9, MUTED)
        sl = d.frame(196, 13, 84, 15, "slot", PANEL2, tp, stroke=LINE)
        d.text(sl, 4, 0, "Filter ▾", 11, FILTER)
        d.rect(tp, 290, 18, 110, 5, "#2a2a2a", "value track")
        d.rect(tp, 290, 18, 40, 5, FILTER, "value")
        d.text(tp, 404, 11, "LP 36%", 12, BRIGHT)
        d.text(tp, 466, 2, "2ND FX", 9, MUTED)
        s2 = d.frame(466, 13, 84, 15, "fx2", PANEL2, tp, stroke=LINE)
        d.text(s2, 4, 0, "Echo ▾", 11, AMOUNT)
        sw = d.frame(570, 4, 132, 22, "clean/overlay", PANEL2, tp, stroke=LINE)
        d.rect(sw, 66, 0, 66, 22, FILTER, "on")
        d.text(sw, 0, 4, "CLEAN", 11, MUTED, width=66, align="center")
        d.text(sw, 66, 4, "OVERLAY", 11, "#000000", width=66, align="center")
        ex = 8
        for nm, col in [("FILTER", FILTER), ("AMOUNT", AMOUNT), ("FX ON", ONOFF), ("SETTING", SETTING), ("STEMS", STEM)]:
            d.rect(tp, ex, 36, 8, 8, col, "lane colour")
            d.text(tp, ex + 12, 32, nm, 10, TXT)
            d.text(tp, ex + 12 + len(nm) * 7 + 4, 32, "✕", 10, MUTED)
            ex += 104
        d.text(tp, 560, 32, "HAND: program  ·  knob still 1 bar → overlay back", 10, MUTED)
        # lanes over the waveform
        X = lambda t: 14 + t * (w - 88)
        d.line(D, [[X(0), wy + 14], [X(.55), wy + 14], [X(.60), wy + 74], [X(.70), wy + 74], [X(.72), wy + 14], [X(1), wy + 14]], FILTER, "lane filter", 2)
        d.line(D, [[X(0), wy + 84], [X(.80), wy + 84], [X(.84), wy + 40], [X(.88), wy + 84], [X(1), wy + 84]], AMOUNT, "lane amount", 2)
        d.rect(D, X(.80), wy + 2, X(.88) - X(.80), 4, ONOFF, "lane on")
        d.line(D, [[X(0), wy + 66], [X(.81), wy + 66], [X(.82), wy + 52], [X(.87), wy + 52], [X(.88), wy + 66], [X(1), wy + 66]], SETTING, "lane setting", 1.5)
        d.rect(D, X(.45), wy + wh - 6, X(.52) - X(.45), 4, STEM, "lane stems")
    else:
        hc = d.frame(0, ay, w - 62, 22, "hotcues", ROW, D)
        for i in range(8):
            cx = i * (w - 62) / 8
            on = mode != "none" and i < 3 and seed is not None
            d.rect(hc, cx + 2, 2, (w - 62) / 8 - 4, 16, ACCENT if (seed is not None and letter == "B" and i < 6) else "#262626", "cue")
            d.text(hc, cx + 8, 3, str(i + 1), 11, "#000000" if (seed is not None and letter == "B" and i < 6) else MUTED)
        d.text(D, 12, ay + 28, "T◂   T▸   ⌄   ---", 13, MUTED)
        d.text(D, w - 260, ay + 28, "⌄ ---     ‹ T ›     🗑  MAP", 12, MUTED)
    return D


DW = 896
deck(3, 121, DW, 322, "A", "Sweet Dreams (Glenn-D mashup)", "Glenn-D", "-04:31", "01:41", "124.00", "+0.0%", 1.0, "open")
deck(1021, 121, DW, 322, "B", "Push The Feeling On (extended)", "Nightcrawlers", "-05:10", "01:45", "124.00", "+0.0%", 2.5, "none")
deck(3, 446, DW, 322, "C", "", "", "", "", "", "", None, "none")
deck(1021, 446, DW, 322, "D", "Finally (Kings of Tomorrow mix)", "CeCe Peniston", "-06:02", "01:38", "124.00", "+0.0%", 4.0, "overlay")

# ---------- mixer column (internal mixing shown; in External mode the DB2 replaces it) ----------
for row, yy in ((0, 121), (1, 446)):
    m = d.frame(901, yy, 118, 322, "mixer", PANEL, root)
    for c, mx in enumerate((14, 74)):
        for k, (lb, ky) in enumerate([("GAIN", 8), ("FLTR", 62), ("KEY", 170), ("PAN", 280)]):
            d.knob(m, mx, ky, 30, 0.5, TXT)
            d.text(m, mx - 6, ky + 33, lb, 9, TXT, width=42, align="center")
        d.text(m, mx + 2, 112, "1  2", 13, TXT)
        d.text(m, mx + 6, 132, "FX", 11, TXT)
        d.text(m, mx + 6, 226, "🎧", 15, TXT)

# ---------- browser ----------
by = 771
B = d.frame(0, by, SW, SH - by, "browser", PANEL, root)
d.rect(B, 0, 0, 246, SH - by, PANEL, "tree")
sbx = d.frame(12, 10, 222, 24, "search", "#1f1f1f", B, stroke=LINE)
d.text(sbx, 8, 3, "⌕ ⌄", 12, MUTED)
d.rect(B, 12, 44, 226, 24, SELECT, "tree sel")
d.text(B, 24, 47, "▾  Track Collection", 14, BRIGHT)
for i, it in enumerate(["≡  All Tracks", "▸  Artists", "▸  Releases", "▸  Labels", "▸  Genres", "▸  Playlists"]):
    d.text(B, 40, 74 + i * 26, it, 14, "#c4c4c4")
fav = [("◆  Preparation", 258), ("■  Track Collection", 530), ("▶  Peak time 124-126", 812), ("not assigned", 1090), ("not assigned", 1368), ("not assigned", 1646)]
for nm, fx in fav:
    if "Track Collection" in nm:
        d.rect(B, fx - 6, 6, 270, 22, SELECT, "fav sel")
    d.text(B, fx, 8, nm, 14, BRIGHT if "not" not in nm else MUTED)
cols = [("#", 290, 40), ("COVER ART", 430, 80), ("TITLE", 512, 250), ("ARTIST", 765, 230), ("BPM", 1000, 60), ("KEY", 1060, 40), ("TRELLIS", 1100, 70), ("RATING", 1180, 80), ("COMMENT", 1270, 200), ("GENRE", 1555, 120)]
for nm, cx, cw in cols:
    d.text(B, cx, 76, nm, 10, MUTED)
rows = [("1", "Sweet Dreams (Glenn-D mashup)", "Glenn-D", "124.00", "8A", True, "A"),
        ("2", "Push The Feeling On (extended)", "Nightcrawlers", "124.00", "9A", False, "B"),
        ("3", "Finally (Kings of Tomorrow mix)", "CeCe Peniston", "124.00", "8A", True, "D"),
        ("4", "Show Me Love (Stonebridge mix)", "Robin S", "123.00", "7A", False, ""),
        ("5", "Lady (Hear Me Tonight)", "Modjo", "126.00", "9A", False, "")]
ry = 92
for i, (n, t, a, bpm, key, tr, ld) in enumerate(rows):
    if i == 0:
        d.rect(B, 250, ry, 1450, 40, SELECT, "row sel")
    d.text(B, 296, ry + 10, n, 14, BRIGHT if i == 0 else TXT)
    d.text(B, 358, ry + 10, ld, 14, BRIGHT)
    d.rect(B, 430, ry, 76, 40, ["#7a3d8c", "#3d6a8c", "#8c3d6a", "#3d8c6a", "#6a3d8c"][i], "cover")
    d.text(B, 512, ry + 10, t, 14, BRIGHT if i == 0 else TXT, "Bold" if i == 0 else "Semibold")
    d.text(B, 765, ry + 10, a, 14, BRIGHT if i == 0 else TXT, "Bold" if i == 0 else "Semibold")
    d.text(B, 1000, ry + 10, bpm, 14, BRIGHT if i == 0 else TXT)
    d.text(B, 1060, ry + 10, key, 14, BRIGHT if i == 0 else TXT)
    if tr:
        d.rect(B, 1112, ry + 15, 10, 10, FILTER, "trellis mark")
    d.text(B, 1180, ry + 12, "• • • • •", 11, MUTED)
    d.text(B, 1555, ry + 10, "House", 14, TXT)
    ry += 40
d.text(B, 258, SH - by - 24, "Deck A: Sweet Dreams (Glenn-D mashup) (124.0 BPM)  ·  Trellis overlay on", 13, MUTED)
d.text(B, 1700, SH - by - 24, "712 songs", 13, MUTED)

d.text(None, 0, SH + 18, "Harvesta 2 on Harvesta 1's look (rc.41 Extended layout). Deck A: advanced panel on the new TRELLIS tab; deck D: overlay on (TRELLIS lit in its stripe). Planning sketch.", 14, TXT, "Medium", width=SW)
d.save("harvesta-screen.json")
