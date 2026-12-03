"""Combine Hub (V2-071, V2-072): install, update, pin, go back, offline bundles, gig lock."""
from fc import *

d = Doc()
W, H = 1440, 900
root = d.frame(0, 0, W, H, "Combine Hub", BG, radius=10, stroke=LINE)

# left navigation
nav = d.frame(0, 0, 230, H, "navigation", PANEL, root)
d.text(nav, 20, 20, "Combine Hub", 16, TXT, "Bold")
d.text(nav, 20, 44, "Offline · private catalogue", 11, MUTED)
ny = 90
for name, active, badge in [("Setups", True, ""), ("Installed", False, "9"), ("Updates", False, "2"), ("Snapshots", False, "4"), ("Offline bundles", False, ""), ("Catalogue", False, ""), ("Settings", False, "")]:
    if active:
        d.rect(nav, 10, ny - 6, 210, 32, SELECT, "active", radius=6)
    d.text(nav, 24, ny, name, 13, TXT if active else MUTED, "SemiBold" if active else "Regular")
    if badge:
        d.text(nav, 180, ny, badge, 11, ACCENT, "SemiBold", width=24, align="right")
    ny += 38
# gig lock box
g = d.frame(14, H - 150, 202, 130, "gig lock", "#2b1f10", nav, radius=8, stroke=FILTER)
d.text(g, 14, 12, "GIG LOCK", 10, FILTER, "Bold")
d.text(g, 14, 30, "On", 20, FILTER, "Bold")
d.text(g, 14, 58, "Setup 'DJ' frozen. No downloads, no updates; the Hub stays closed while Combine Pro plays.", 10, "#e0b070", width=176)

# main area
mx = 250
d.text(root, mx, 24, "Setups", 22, TXT, "Bold")
d.text(root, mx, 54, "Pick what this laptop is for. A setup is a set of modules, a layout and controller mappings.", 12, MUTED)
cards = [
    ("DJ", "Harvesta 2 · Crate · Console", "Pinned · locked for the gig", True, ACCENT),
    ("Live performer", "Clips · Synthesizer · Drum machine · Crate", "Not installed · 640 MB", False, AMOUNT),
    ("Prep at home", "Crate · Audio editor · Combine Assist", "Installed · follows updates", False, GOLD),
]
cx = mx
for name, mods, state, active, col in cards:
    c = d.frame(cx, 84, 370, 130, "setup " + name, PANEL, root, radius=10, stroke=col if active else LINE)
    d.rect(c, 0, 0, 370, 4, col, "bar")
    d.text(c, 16, 16, name, 17, TXT, "Bold")
    d.text(c, 16, 44, mods, 12, MUTED, width=338)
    d.text(c, 16, 70, state, 11, col if active else MUTED, "Medium")
    d.button(c, 16, 92, 110 if not active else 90, 26, "Open" if active else ("Install" if "Not" in state else "Switch"), size=10)
    cx += 386

# installed in this setup
ty = 236
d.text(root, mx, ty, "In setup 'DJ'", 15, TXT, "SemiBold")
d.text(root, mx + 160, ty + 2, "versions pinned 13 Nov, 21:40", 11, MUTED)
cols = [("Module or block", 300), ("Version", 110), ("Pinned", 80), ("Origin", 150), ("Update", 170), ("Health", 110), ("Size", 80), ("", 150)]
hx = mx
for nm, cw in cols:
    d.text(root, hx, ty + 34, nm, 10, MUTED, "Medium")
    hx += cw
d.rect(root, mx, ty + 52, W - mx - 24, 1, LINE, "rule")
rows = [
    ("Combine Engine", "2.0.3", True, "verified", "2.0.4 available", "OK", "38 MB"),
    ("Harvesta 2 (DJ)", "2.0.1", True, "verified", "up to date", "OK", "61 MB"),
    ("Crate", "2.0.2", True, "verified", "2.1.0 available", "OK", "24 MB"),
    ("Combine Console", "2.0.0", True, "verified", "up to date", "OK", "9 MB"),
    ("Drum machine (block)", "1.2.0", True, "verified", "up to date", "OK", "18 MB"),
    ("Stems (block)", "1.1.4", True, "verified", "up to date", "OK", "310 MB"),
    ("X1 MK1 layer script", "0.3.1", True, "unverified", "—", "OK", "40 KB"),
    ("Tape echo (VST3, yours)", "3.1", False, "outside plugin", "—", "OK", "—"),
]
ry = ty + 64
for name, ver, pin, origin, upd, health, size in rows:
    rx = mx
    d.text(root, rx, ry, name, 12, TXT, "Medium"); rx += 300
    d.text(root, rx, ry, ver, 12, TXT); rx += 110
    d.text(root, rx, ry, "📌" if pin else "", 12, TXT); rx += 80
    if origin == "verified":
        b = d.frame(rx, ry - 3, 92, 22, "verified badge", "#1e2a1a", root, radius=11, stroke=OK)
        d.text(b, 0, 4, "✓ verified", 10, OK, "SemiBold", width=92, align="center")
    else:
        d.text(root, rx, ry, origin, 11, MUTED)
    rx += 150
    d.text(root, rx, ry, upd, 12, ACCENT if "available" in upd else MUTED, "Medium" if "available" in upd else "Regular"); rx += 170
    d.dot(root, rx, ry + 3, 9, OK); d.text(root, rx + 16, ry, health, 11, MUTED); rx += 110
    d.text(root, rx, ry, size, 11, MUTED); rx += 80
    if "available" in upd:
        d.button(root, rx, ry - 5, 120, 24, "Update (locked)", fill=PANEL2, color=DIM, size=10)
    ry += 34

# snapshots and go back
sy = ry + 20
s = d.frame(mx, sy, 560, H - sy - 24, "snapshots", PANEL, root, radius=10, stroke=LINE)
d.text(s, 16, 14, "Snapshots", 15, TXT, "SemiBold")
d.text(s, 16, 38, "Saved before every update. Go back restores every version in one step; your library and settings are never touched.", 11, MUTED, width=528)
yy = 78
for when, what in [("13 Nov 21:40", "Gig set (pinned)"), ("12 Nov 18:02", "Before Crate 2.0.2"), ("10 Nov 09:15", "Before Engine 2.0.3"), ("07 Nov 20:30", "First install")]:
    d.text(s, 16, yy, when, 12, TXT, "Medium")
    d.text(s, 150, yy, what, 12, MUTED)
    d.button(s, 430, yy - 5, 110, 24, "Go back", size=10)
    yy += 34

# offline bundles
o = d.frame(mx + 576, sy, W - mx - 576 - 24, H - sy - 24, "offline bundles", PANEL, root, radius=10, stroke=LINE)
d.text(o, 16, 14, "Offline bundle", 15, TXT, "SemiBold")
d.text(o, 16, 38, "For the gig laptop, which has no internet: export this setup with every module, signed, to a USB stick; install it there from the file.", 11, MUTED, width=560)
d.button(o, 16, 86, 200, 32, "Export 'DJ' bundle…", fill=SELECT, color=ACCENT, stroke=ACCENT, size=11)
d.button(o, 230, 86, 200, 32, "Install from a bundle…", size=11)
d.text(o, 16, 140, "Engine and modules update separately. A combination that does not match is refused with the reason. Packages from the in-house pipeline carry the verified badge; anything else works fully without it.", 11, MUTED, width=560)

d.text(None, 0, H + 16, "Combine Hub (V2-071, V2-072): setups, pinned versions, verified badge, snapshots with one-step go back, offline bundles, gig lock. Planning sketch.", 14, TXT, "Medium", width=W)
d.save("hub.json")
