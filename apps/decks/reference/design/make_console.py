"""Combine Console (V2-066): the engine's mixing-desk screen, one laptop, one user (v2)."""
from fc import *

d = Doc()
SW, SH = 1920, 1080
root = d.frame(0, 0, SW, SH, "Combine Console", BG)

# top: clock and transport
top = d.frame(0, 0, SW, 56, "clock bar", PANEL, root, stroke=LINE)
d.text(top, 16, 10, "Combine Console", 15, TXT, "Bold")
d.text(top, 16, 32, "Combine Engine", 11, MUTED)
for i, (lbl, val, col) in enumerate([("TEMPO", "124.00", TXT), ("BAR . BEAT", "97 . 3", TXT), ("CLOCK", "Leader  (Ableton Link ready)", TXT),
                                     ("MASTERING", "Live: Club", FILTER), ("RECORD", "Mix + each deck", REC)]):
    x = 260 + i * 250
    d.text(top, x, 9, lbl, 9, MUTED, "Medium")
    d.text(top, x, 25, val, 15, col, "SemiBold")
d.text(top, 1520, 9, "CORES", 9, MUTED, "Medium")
for c, v in enumerate([0.34, 0.21, 0.28, 0.12]):
    d.rect(top, 1520 + c * 30, 26, 24, 20, PANEL3, "core", radius=3)
    d.rect(top, 1520 + c * 30, 26 + 20 * (1 - v), 24, 20 * v, ACCENT, "core load", radius=3)
d.text(top, 1660, 9, "SOUND CARD", 9, MUTED, "Medium")
d.text(top, 1660, 25, "Xone:DB2  48 kHz / 512", 13, TXT, "SemiBold")

# strips
strips = [
    ("DECK A", "Track", "Harvesta", ["Trellis: Filter", "Key lock", "Stems"], "DB2 ch 1", 0.72, ACCENT, True),
    ("DECK B", "Track", "Harvesta", ["Key lock"], "DB2 ch 2", 0.55, ACCENT, False),
    ("DECK C", "Loop", "Harvesta", ["Echo (plugin)"], "DB2 ch 3", 0.40, GOLD, False),
    ("DECK D", "Stems", "Harvesta", ["Trellis: Filter", "Stems"], "DB2 ch 4", 0.62, GOLD, True),
    ("DECK E", "Drum machine", "Block", ["Drive", "Compressor"], "shared with ch 3", 0.48, AMOUNT, False),
    ("SAMPLER", "Sampler", "Block", ["—"], "shared with ch 4", 0.20, AMOUNT, False),
]
returns = [("RETURN 1", "Delay", 0.30), ("RETURN 2", "Reverb", 0.25)]
SX, SY, SWD, SHT, GAP = 16, 72, 186, 900, 10


def strip(x, name, kind, origin, inserts, out, level, col, trellis, is_return=False, ret_fx=None):
    s = d.frame(x, SY, SWD, SHT, "strip " + name, PANEL, root, radius=8, stroke=LINE)
    d.rect(s, 0, 0, SWD, 5, col, "colour bar")
    d.text(s, 12, 14, name, 13, TXT, "Bold")
    d.text(s, 12, 34, kind if not is_return else ret_fx, 11, col if not is_return else MUTED, "Medium")
    d.text(s, 12, 50, origin if not is_return else "shared effect", 9, MUTED)
    # input / output routing
    d.text(s, 12, 74, "IN", 9, MUTED, "Medium")
    io = d.frame(12, 88, SWD - 24, 24, "input", PANEL2, s, radius=5, stroke=LINE)
    d.text(io, 8, 5, ("Deck " + name[-1] if name.startswith("DECK") else name.title()) if not is_return else "Sends", 11, TXT)
    # inserts
    d.text(s, 12, 126, "INSERTS", 9, MUTED, "Medium")
    iy = 140
    for ins in (inserts if not is_return else [ret_fx]):
        c = FILTER if ins.startswith("Trellis") else TXT
        f = d.frame(12, iy, SWD - 24, 26, "insert " + ins, PANEL2, s, radius=5, stroke=FILTER if ins.startswith("Trellis") else LINE)
        d.text(f, 8, 6, ins, 11, c, "Medium")
        iy += 30
    d.frame(12, iy, SWD - 24, 26, "empty slot", PANEL, s, radius=5, stroke=LINE)
    d.text(s, 20, iy + 6, "+ add", 11, DIM)
    # sends
    if not is_return:
        d.text(s, 12, 290, "SENDS", 9, MUTED, "Medium")
        d.knob(s, 30, 306, 40, 0.35, AMOUNT, "Delay")
        d.knob(s, 106, 306, 40, 0.15, AMOUNT, "Reverb")
    # pan
    d.text(s, 12, 380, "PAN", 9, MUTED, "Medium")
    d.rect(s, 12, 398, SWD - 24, 6, PANEL3, "pan track", radius=3)
    d.rect(s, SWD / 2 - 1, 394, 2, 14, TXT, "pan centre")
    # fader + meter
    fy, fh = 430, 330
    d.rect(s, 60, fy, 6, fh, PANEL3, "fader track", radius=3)
    d.rect(s, 42, fy + fh * (1 - level) - 12, 42, 24, "#3a3f47", "fader cap", radius=4, stroke=LINE)
    for k in range(6):
        d.text(s, 14, fy + k * fh / 5 - 6, ["+6", "0", "-6", "-12", "-24", "-∞"][k], 9, DIM)
    d.meter(s, 108, fy, 12, fh, level * 0.95, peak=level)
    d.meter(s, 124, fy, 12, fh, level * 0.9, peak=level * 0.97)
    d.text(s, 108, fy + fh + 6, "-6.2", 10, MUTED, width=40)
    # mute solo cue
    by = 790
    d.button(s, 12, by, 48, 28, "M")
    d.button(s, 68, by, 48, 28, "S")
    d.button(s, 124, by, 50, 28, "CUE", fill=SELECT if name == "DECK B" else PANEL2, color=ACCENT if name == "DECK B" else TXT)
    # output
    d.text(s, 12, 830, "OUT", 9, MUTED, "Medium")
    o = d.frame(12, 846, SWD - 24, 24, "output", PANEL2, s, radius=5, stroke=LINE)
    d.text(o, 8, 5, out if not is_return else "Main", 11, TXT)
    if trellis:
        d.dot(s, SWD - 24, 16, 10, FILTER, "overlay indicator")


x = SX
for st in strips:
    strip(x, *st)
    x += SWD + GAP
for name, fx, lvl in returns:
    strip(x, name, "", "", [], "Main", lvl, "#8f7fe0", False, True, fx)
    x += SWD + GAP

# main channel with the mastering chain
mw = SW - x - 16
m = d.frame(x, SY, mw, SHT, "main channel", PANEL, root, radius=8, stroke=FILTER)
d.rect(m, 0, 0, mw, 5, FILTER, "colour bar")
d.text(m, 14, 14, "MAIN", 14, TXT, "Bold")
d.text(m, 14, 36, "Recording and stream", 11, MUTED)
d.text(m, 14, 70, "MASTERING CHAIN", 9, MUTED, "Medium")
cy = 86
for name, val in [("Tonal EQ", "Club curve"), ("Multiband dynamics", "Glue"), ("Imager", "Width 105%"), ("Saturation", "Tape, light"), ("Limiter", "Ceiling -1.0 dBTP")]:
    f = d.frame(14, cy, mw - 28, 40, "stage " + name, PANEL2, m, radius=6, stroke=LINE)
    d.text(f, 10, 5, name, 12, TXT, "SemiBold")
    d.text(f, 10, 22, val, 10, MUTED)
    d.dot(f, mw - 28 - 22, 15, 10, OK, "on")
    cy += 46
d.text(m, 14, cy + 6, "LOUDNESS", 9, MUTED, "Medium")
d.text(m, 14, cy + 22, "-9.4 LUFS short-term", 15, TXT, "SemiBold")
d.text(m, 14, cy + 44, "Target -9  ·  true peak -1.2", 10, MUTED)
d.meter(m, mw - 70, 430, 16, 330, 0.82, 0.88)
d.meter(m, mw - 48, 430, 16, 330, 0.8, 0.86)
d.text(m, 14, 440, "In external mode the room sound is mixed on the Xone:DB2. The main channel here carries the DB2's master returned over USB, for recording, the stream and mastering after the fact.", 11, MUTED, width=mw - 100)
d.button(m, 14, 790, mw - 28, 30, "Master a recording offline…", size=11)
d.text(m, 14, 830, "OUT", 9, MUTED, "Medium")
o = d.frame(14, 846, mw - 28, 24, "main out", PANEL2, m, radius=5, stroke=LINE)
d.text(o, 8, 5, "Recorder · Stream", 11, TXT)

d.text(None, 0, SH + 16, "Combine Console (V2-066): one strip per sound source, inserts, sends, returns and the main channel with its mastering chain; strips draw themselves from each block's controls. Orange = a Trellis slot. Planning sketch.", 14, TXT, "Medium", width=SW)
d.save("console.json")
