"""Export packs (V2-077) and Set check (V2-078), side by side."""
from fc import *

d = Doc()

# ---------------- export pack dialog ----------------
EW, EH = 760, 780
e = d.frame(0, 0, EW, EH, "Export pack", PANEL, None, radius=12, stroke=LINE)
d.text(e, 24, 20, "Export pack", 20, TXT, "Bold")
d.text(e, 24, 50, "Copies of the songs with their cues, in a folder outside your library. Your originals are never used or changed.", 12, MUTED, width=EW - 48)
d.text(e, 24, 92, "PLAYLIST", 10, MUTED, "Medium")
p = d.frame(24, 108, 340, 32, "playlist", PANEL2, e, radius=6, stroke=LINE)
d.text(p, 12, 8, "Peak time 124-126  ·  25 songs  ·  1.4 GB", 12, TXT)
d.text(e, 24, 158, "DESTINATION", 10, MUTED, "Medium")
dests = [("Serato", True), ("Pioneer USB", False), ("rekordbox", False), ("Traktor", False), ("Engine DJ", False), ("VirtualDJ", False), ("Mixxx", False), ("Combine Pro", False)]
x, y = 24, 174
for i, (name, sel) in enumerate(dests):
    b = d.frame(x, y, 170, 40, "dest " + name, SELECT if sel else PANEL2, e, radius=8, stroke=ACCENT if sel else LINE)
    d.text(b, 0, 12, name, 13, ACCENT if sel else TXT, "SemiBold" if sel else "Medium", width=170, align="center")
    x += 180
    if i == 3:
        x, y = 24, y + 50
d.text(e, 24, 290, "FOLDER", 10, MUTED, "Medium")
f = d.frame(24, 306, EW - 160, 32, "folder", PANEL2, e, radius=6, stroke=LINE)
d.text(f, 12, 8, "D:\\Exports\\Peak time 124-126 (Serato)", 12, TXT)
d.button(e, EW - 128, 306, 104, 32, "Choose…", size=11)
d.text(e, 24, 360, "OPTIONS", 10, MUTED, "Medium")
opts = [("Write cues into the copies (Serato keeps cues inside the file)", True), ("Trellis markers: a named cue at each burst of moves", True),
        ("Correct the MP3 start offset for Serato", True), ("Include stems as separate files", False)]
oy = 380
for t, on in opts:
    d.rect(e, 24, oy, 18, 18, ACCENT if on else PANEL2, "checkbox", radius=4, stroke=LINE)
    if on:
        d.text(e, 27, oy, "✓", 12, "#0e1013", "Bold")
    d.text(e, 52, oy + 1, t, 12, TXT)
    oy += 30
# what will not carry
w = d.frame(24, 506, EW - 48, 150, "will not carry", "#2b1f10", e, radius=8, stroke=FILTER)
d.text(w, 14, 12, "WHAT SERATO CANNOT HOLD (reported after export too)", 10, FILTER, "Bold")
for i, t in enumerate(["Trellis overlays on 6 songs: only the hint markers carry", "Hot cues beyond 8 on 2 songs: the first 8 are kept",
                       "Mix-in and mix-out markers: written as named memory cues", "Module settings (drum machine patterns, sampler slices): stay in Crate"]):
    d.text(w, 14, 34 + i * 26, "•  " + t, 12, "#e0b070", width=EW - 76)
d.button(e, 24, EH - 64, 160, 40, "Cancel", size=12)
d.button(e, EW - 224, EH - 64, 200, 40, "Build pack", fill="#1e2a1a", color=OK, stroke=OK, size=13, weight="SemiBold")

# ---------------- set check ----------------
SX = EW + 60
SWD, SH = 980, 780
s = d.frame(SX, 0, SWD, SH, "Set check", PANEL, None, radius=12, stroke=LINE)
d.text(s, 24, 20, "Set check", 20, TXT, "Bold")
d.text(s, 24, 50, "Is 'Saturday warm-up' ready to play on this laptop?", 12, MUTED)
summary = [("21", "ready", OK), ("2", "need analysis", GOLD), ("1", "missing file", REC), ("1", "grid to check", GOLD)]
x = 24
for n, lbl, col in summary:
    c = d.frame(x, 84, 220, 64, "summary " + lbl, PANEL2, s, radius=8, stroke=LINE)
    d.text(c, 16, 10, n, 24, col, "Bold")
    d.text(c, 70, 20, lbl, 13, TXT, "Medium")
    x += 232
cols = [("Song", 300), ("File", 90), ("Analysed", 100), ("Grid", 90), ("Stems", 80), ("Trellis blocks", 120), ("", 150)]
hx = 24
for nm, cw in cols:
    d.text(s, hx, 172, nm, 10, MUTED, "Medium"); hx += cw
d.rect(s, 24, 190, SWD - 48, 1, LINE, "rule")
rows = [
    ("Sweet Dreams (Glenn-D mashup)", "ok", "ok", "ok", "ok", "ok", ""),
    ("Finally (Kings of Tomorrow mix)", "ok", "ok", "ok", "ok", "ok", ""),
    ("Gypsy Woman (La Da Dee)", "missing", "-", "-", "-", "-", "Find file…"),
    ("Big Love (Pete Heller mix)", "ok", "no", "no", "no", "-", "Analyse"),
    ("Plastic Dreams", "ok", "ok", "drifts", "ok", "-", "Open grid"),
    ("Insomnia (Monster mix)", "ok", "no", "no", "no", "-", "Analyse"),
    ("Lady (Hear Me Tonight)", "ok", "ok", "ok", "ok", "ok", ""),
]
ry = 202
for r in rows:
    rx = 24
    for (nm, cw), val in zip(cols, r):
        if nm == "":
            if val:
                d.button(s, rx, ry - 5, 120, 24, val, size=10)
        elif nm == "Song":
            d.text(s, rx, ry, val, 12, TXT, "Medium")
        else:
            col = OK if val == "ok" else (REC if val == "missing" else (GOLD if val in ("no", "drifts") else MUTED))
            d.text(s, rx, ry, val, 12, col, "Medium" if val != "-" else "Regular")
        rx += cw
    ry += 34
d.text(s, 24, ry + 10, "+ 18 more, all ready", 11, MUTED)
d.button(s, 24, SH - 64, 260, 40, "Get it ready (analyse 2, find 1)", fill=SELECT, color=ACCENT, stroke=ACCENT, size=12, weight="SemiBold")
d.text(s, 300, SH - 52, "Checks files, analysis, grids, stems and the blocks each Trellis overlay needs, then fixes what it can in one go.", 11, MUTED, width=SWD - 330)

d.text(None, 0, SH + 20, "Export packs (V2-077) and Set check (V2-078). Planning sketches.", 14, TXT, "Medium", width=SX + SWD)
d.save("export-setcheck.json")
