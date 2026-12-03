"""Crate (V2-074): the Sounds shelf, using a track region as a sample, and the small audio editor."""
from fc import *

d = Doc()
W, H = 1600, 960
root = d.frame(0, 0, W, H, "Crate: Sounds shelf and editor", BG, radius=10, stroke=LINE)

# left: shelves
side = d.frame(0, 0, 250, H, "shelves", PANEL, root)
d.text(side, 18, 18, "Crate", 18, TXT, "Bold")
d.text(side, 18, 44, "one library for every module", 11, MUTED)
yy = 84
for name, n, active in [("Tracks", "712", False), ("Recordings", "38", False), ("Sounds", "1,204", True)]:
    if active:
        d.rect(side, 8, yy - 6, 234, 30, SELECT, "active", radius=6)
    d.text(side, 20, yy, name, 13, TXT if active else MUTED, "SemiBold" if active else "Regular")
    d.text(side, 180, yy, n, 11, MUTED, width=50, align="right")
    yy += 36
d.text(side, 18, yy + 10, "SOUNDS", 10, MUTED, "Medium")
yy += 36
for name in ["Kicks", "Snares and claps", "Hats and percussion", "Crashes (drum fill)", "Loops", "Clips from tracks", "Vocal chops", "My kits"]:
    d.text(side, 22, yy, name, 12, TXT if name == "Clips from tracks" else TXT, "SemiBold" if name == "Clips from tracks" else "Regular")
    yy += 26
d.text(side, 18, yy + 16, "Every module asks Crate for audio. The sampler, the drum machine and Harvesta all show this same browser.", 11, MUTED, width=214)

# search and sound grid
mx = 270
sb = d.frame(mx, 18, 820, 32, "search", PANEL2, root, radius=6, stroke=LINE)
d.text(sb, 12, 8, "tag:vocal  bpm:120-126  key:8A", 12, TXT)
d.button(root, mx + 834, 18, 150, 32, "New clip from track", fill=SELECT, color=ACCENT, stroke=ACCENT, size=11)
cols = [("Name", 300), ("From", 260), ("Length", 80), ("BPM", 70), ("Key", 60), ("Tags", 210), ("Used by", 200)]
hx = mx
for nm, cw in cols:
    d.text(root, hx, 70, nm, 10, MUTED, "Medium"); hx += cw
d.rect(root, mx, 88, W - mx - 20, 1, LINE, "rule")
rows = [
    ("Sweet Dreams vocal hook", "Track region: Sweet Dreams, 1:42-1:50", "4 bars", "124", "8A", "vocal, hook", "Sampler pad 1"),
    ("Finally piano stab", "Track region: Finally, 0:31-0:33", "1 beat", "124", "8A", "keys, stab", "Sampler pad 2"),
    ("Kick 909 tight", "Kit: My house kit", "one-shot", "-", "-", "kick", "Drum machine"),
    ("Crash wide 03", "Built-in crash bank", "one-shot", "-", "-", "crash, fill", "Drum fill"),
    ("Saturday mix 2:14:00 drop", "Recording: Saturday mix", "8 bars", "124", "9A", "recorded, drop", "-"),
]
ry = 100
for i, r in enumerate(rows):
    if i == 0:
        d.rect(root, mx, ry - 5, W - mx - 20, 28, SELECT, "selected", radius=4)
    rx = mx
    for (nm, cw), val in zip(cols, r):
        col = TXT if i == 0 else TXT
        if nm == "From" and val.startswith("Track region"):
            col = GOLD
        d.text(root, rx, ry, val, 12, col, "Medium" if nm == "Name" else "Regular", width=cw - 10)
        rx += cw
    ry += 32
d.text(root, mx, ry + 6, "A clip from a track is a pointer to the track plus a region: the original file is never copied or changed. Tempo, key, grid and stems come with it.", 11, MUTED, width=W - mx - 40)

# editor
ey = 330
e = d.frame(mx, ey, W - mx - 20, H - ey - 20, "audio editor", PANEL, root, radius=10, stroke=LINE)
EW = W - mx - 20
d.text(e, 16, 14, "Editor", 15, TXT, "SemiBold")
d.text(e, 90, 16, "Sweet Dreams vocal hook  ·  region of Sweet Dreams (Glenn-D mashup)  ·  original untouched", 12, MUTED)
# overview of the whole track with the region highlighted
d.text(e, 16, 46, "TRACK", 9, MUTED, "Medium")
d.waveform(e, 16, 60, EW - 32, 40, 1.0, n=200)
d.rect(e, 16 + (EW - 32) * 0.27, 56, (EW - 32) * 0.06, 48, GOLD, "region", radius=3, opacity=0.25)
d.rect(e, 16 + (EW - 32) * 0.27, 56, 2, 48, GOLD, "region start")
d.rect(e, 16 + (EW - 32) * 0.33 - 2, 56, 2, 48, GOLD, "region end")
# zoomed region with grid, stems and fades
d.text(e, 16, 116, "REGION  (snaps to the beat grid)", 9, MUTED, "Medium")
zx, zy, zw, zh = 16, 132, EW - 32, 200
d.rect(e, zx, zy, zw, zh, PANEL, "region bg", radius=6)
for b in range(17):
    d.rect(e, zx + b * zw / 16, zy, 1, zh, "#3a4049" if b % 4 else "#56606c", "grid")
d.waveform(e, zx + 6, zy + 20, zw - 12, zh - 40, 2.2, n=160, color="#6f7a87")
d.line(e, [[zx, zy + zh], [zx + 60, zy + 8]], GOLD, "fade in", 2)
d.line(e, [[zx + zw - 120, zy + 8], [zx + zw, zy + zh]], GOLD, "fade out", 2)
for i, b in enumerate(["1", "2", "3", "4"]):
    d.text(e, zx + i * zw / 4 + 6, zy + 4, "bar " + b, 9, MUTED)
# tools
ty = 350
tools = ["Trim", "Fade in", "Fade out", "Level  -1.0 dB", "Split at markers", "Vocals only (stem)", "Reverse"]
tx = 16
for t in tools:
    w = 26 + len(t) * 7
    d.button(e, tx, ty, w, 30, t, size=11, fill=SELECT if t.startswith("Vocals") else PANEL2, color=ACCENT if t.startswith("Vocals") else TXT)
    tx += w + 8
d.text(e, 16, 398, "SAVE AS", 9, MUTED, "Medium")
d.button(e, 16, 414, 160, 32, "Save clip (pointer)", fill="#1e2a1a", color=OK, stroke=OK, size=11)
d.button(e, 184, 414, 170, 32, "Render to a new file…", size=11)
d.button(e, 362, 414, 190, 32, "Master offline…", size=11)
d.button(e, 560, 414, 150, 32, "Send to sampler", size=11)
d.text(e, 16, 462, "Edits are stored as a list and applied on playback or export. Rendering writes a new file in Combine Pro's own data folder; a song in the music folder is never changed, moved, renamed or deleted.", 11, MUTED, width=EW - 32)
d.text(e, 16, 500, "Not a multitrack editor: arranging and layering would be a module of its own.", 11, DIM, width=EW - 32)

d.text(None, 0, H + 16, "Crate (V2-074): the Sounds shelf, a clip that points at a region of a track, and the small audio editor. Planning sketch.", 14, TXT, "Medium", width=W)
d.save("crate.json")
