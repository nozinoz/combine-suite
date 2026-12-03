"""HV-108 Vinyl mode, photographic mock-up: the user's top-down 1200 reference and the
gold Vestax PCV-275 photo, flattened, cut to 2 channels, logos and model text removed.
Output: hv108-vinyl-photo.png (1706 x 960). Planning mock-up, private."""
import math, sys
import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

REF = "refs/"
FD = "C:/Windows/Fonts/"
SERIF_B = FD + "SCHLBKB.TTF"      # turntable wordmark: heavy bracketed serif, in the turntable's style
SERIF_BI = FD + "SCHLBKBI.TTF"
SANS_B = FD + "arialbd.ttf"       # mixer wordmark: heavy grotesque, in the mixer's style
SANS = FD + "arial.ttf"
deck_src = Image.open(REF + "hv108-deck-ref-1200-topdown.jpg").convert("RGB")
mix_src = Image.open(REF + "hv108-mixer-ref-vestax-pcv275-gold.webp").convert("RGB")


def persp(img, quad, W, H):
    dst = [(0, 0), (W, 0), (W, H), (0, H)]
    A, B = [], []
    for (x, y), (X, Y) in zip(dst, quad):
        A.append([x, y, 1, 0, 0, 0, -X * x, -X * y]); B.append(X)
        A.append([0, 0, 0, x, y, 1, -Y * x, -Y * y]); B.append(Y)
    c = np.linalg.solve(np.array(A, float), np.array(B, float)).tolist()
    return img.transform((W, H), Image.PERSPECTIVE, c, Image.BICUBIC)


def patch(img, box, src_box):
    """Cover box with a stretched copy of a clean area (removes text/logos)."""
    p = img.crop(src_box).resize((box[2] - box[0], box[3] - box[1]), Image.BICUBIC)
    img.paste(p.filter(ImageFilter.GaussianBlur(1)), box[:2])


# ---------- mixer: the user's own Photoshop 2-channel design --------------------------------
mixer = Image.open(REF + "hv108-mixer-user-template.webp").convert("RGB")    # 796 x 1293
mixer = mixer.crop((30, 18, 766, 1278))
a = np.asarray(mixer).astype(float)
c = np.median(a[60:120, 300:380].reshape(-1, 3), 0)                       # panel colour next to the logo
fill = np.clip(c + np.random.default_rng(1).normal(0, 2.0, (95, 300, 1)), 0, 255).astype(np.uint8)
mixer.paste(Image.fromarray(fill).filter(ImageFilter.GaussianBlur(0.7)), (60, 40))   # logo left out in the app (user rule)
md = ImageDraw.Draw(mixer)
MUTED_RED = (170, 54, 46)
mk = Image.open("../brand/pack/harvesta-mark-black-1024.png").convert("RGBA")
ma = mk.getchannel("A") if mk.getchannel("A").getextrema()[0] < 255 else Image.eval(mk.convert("L"), lambda v: 255 - v)
ma = ma.resize((50, 50), Image.LANCZOS)
mark = Image.new("RGBA", (50, 50), MUTED_RED + (255,)); mark.putalpha(ma)
mixer.paste(mark, (92, 56), mark)
md.text((150, 60), "Harvesta", font=ImageFont.truetype(SANS_B, 38), fill=MUTED_RED)
md.text((152, 104), "VINYL MODE", font=ImageFont.truetype(SANS_B, 12), fill=(84, 74, 60))
MW, MH = mixer.size

# ---------- deck: crop the plinth, remove text, add a record --------------------------
gold_deck = Image.open(REF + "hv108-deck-user-1200-gold.webp").convert("RGB")   # 2000 x 1549, the user's pick
deck = gold_deck.crop((12, 10, 1988, 1540))
PCX, PCY, PR = 788 - 12, 768 - 10, 616       # platter centre and record radius in the crop
STK = 520


def flat_fill(img, box):
    a = np.asarray(img).astype(float)
    x0, y0, x1, y1 = box
    ring = np.concatenate([a[y0 - 6:y0, x0:x1].reshape(-1, 3), a[y1:y1 + 6, x0:x1].reshape(-1, 3)])
    c = np.median(ring, 0)
    fill = np.clip(c + np.random.default_rng(x0).normal(0, 1.5, (y1 - y0, x1 - x0, 1)), 0, 255).astype(np.uint8)
    img.paste(Image.fromarray(fill), (x0, y0))


for bx in ((1290, 1415, 1640, 1495), (1665, 1420, 1900, 1500)):   # brand/model text and the Gold Edition plate
    flat_fill(deck, (bx[0] - 12, bx[1] - 10, bx[2] - 12, bx[3] - 10))
dd = ImageDraw.Draw(deck)
dd.text((1300, 1418), "Harvesta", font=ImageFont.truetype(SERIF_B, 40), fill=(30, 30, 30))
dd.text((1302, 1468), "DIRECT DRIVE   ·   VINYL MODE", font=ImageFont.truetype(SANS, 15), fill=(40, 40, 40))
dd.rectangle((1664, 1422, 1874, 1482), fill=(14, 14, 14), outline=(190, 160, 80), width=3)
fv = ImageFont.truetype(SERIF_BI, 30)
tw = dd.textlength("Vinyl Mode", font=fv)
dd.text((1769 - tw / 2, 1426), "Vinyl Mode", font=fv, fill=(214, 182, 96))
fs = ImageFont.truetype(SANS_B, 11)
tw = dd.textlength("HARVESTA  ·  EDITION", font=fs)
dd.rectangle((1676, 1462, 1862, 1476), fill=(200, 168, 84))
dd.text((1769 - tw / 2, 1463), "HARVESTA  ·  EDITION", font=fs, fill=(14, 14, 14))

def record(deckimg, cx, cy, R, label_rgb, title, artist, loud):
    S = 3
    lay = Image.new("RGBA", (2 * R * S, 2 * R * S), (0, 0, 0, 0))
    dr = ImageDraw.Draw(lay)
    C = R * S
    dr.ellipse((0, 0, 2 * C, 2 * C), fill=(14, 14, 15, 255))
    inner, outer = 0.36 * C, 0.97 * C
    n = 320
    for i in range(n):
        r = outer - i * (outer - inner) / n
        seg = loud[int(i / n * len(loud))]
        v = int(18 + 30 * seg + (6 if i % 2 else 0))
        dr.ellipse((C - r, C - r, C + r, C + r), outline=(v, v, v + 2, 255), width=1)
    lr = 0.33 * C
    dr.ellipse((C - lr, C - lr, C + lr, C + lr), fill=label_rgb + (255,))
    try:
        f1 = ImageFont.truetype("segoeuib.ttf", int(R * 0.06 * S)); f2 = ImageFont.truetype("segoeui.ttf", int(R * 0.048 * S))
    except OSError:
        f1 = f2 = ImageFont.load_default()
    for txt, f, dy in ((title, f1, -0.17), (artist, f2, -0.09), ("33⅓ RPM", f2, 0.12)):
        w = dr.textlength(txt, font=f)
        dr.text((C - w / 2, C + dy * C), txt, font=f, fill=(250, 250, 250, 255))
    sp = R * 0.022 * S
    dr.ellipse((C - sp, C - sp, C + sp, C + sp), fill=(200, 200, 205, 255))
    sheen = Image.new("L", lay.size, 0)
    sd = ImageDraw.Draw(sheen)
    sd.pieslice((0, 0, 2 * C, 2 * C), 200, 235, fill=38)
    sd.pieslice((0, 0, 2 * C, 2 * C), 20, 55, fill=28)
    sheen = sheen.filter(ImageFilter.GaussianBlur(R * 0.08 * S))
    white = Image.new("RGBA", lay.size, (255, 255, 255, 0)); white.putalpha(sheen)
    mask = Image.new("L", lay.size, 0); ImageDraw.Draw(mask).ellipse((0, 0, 2 * C, 2 * C), fill=255)
    lay = Image.alpha_composite(lay, Image.composite(white, Image.new("RGBA", lay.size, (0, 0, 0, 0)), mask))
    lay = lay.resize((2 * R, 2 * R), Image.LANCZOS)
    deckimg.paste(lay, (cx - R, cy - R), lay)


deck1, deck2 = deck.copy(), deck.copy()
loud = [0.2, 0.6, 0.9, 0.8, 0.4, 0.95, 0.9, 0.7, 0.3, 0.85, 0.9, 0.6, 0.2, 0.75, 0.95, 0.5, 0.25]
record(deck1, PCX, PCY, PR, (176, 38, 44), "Track title", "Artist", loud)
# cue and loop stickers on deck 1's record
d1 = ImageDraw.Draw(deck1)
for ang, colr, t in ((-60, (255, 205, 50), "CUE 1"), (25, (90, 210, 110), "LOOP"), (150, (255, 205, 50), "CUE 2")):
    a = math.radians(ang); sx, sy = PCX + STK * math.cos(a), PCY + STK * math.sin(a)
    d1.rounded_rectangle((sx - 55, sy - 24, sx + 55, sy + 24), 8, fill=colr)

d2 = ImageDraw.Draw(deck2)
d2.ellipse((PCX - 628, PCY - 628, PCX + 628, PCY + 628), fill=(17, 17, 18))
d2.ellipse((PCX - 600, PCY - 600, PCX + 600, PCY + 600), outline=(196, 164, 84), width=5)
fm = ImageFont.truetype(SERIF_B, 200)
word = "Harvesta"
tw = d2.textlength(word, font=fm)
size = int(200 * 1000 / tw)
fm = ImageFont.truetype(SERIF_B, size)
L = Image.new("RGBA", deck2.size, (0, 0, 0, 0)); ld = ImageDraw.Draw(L)
bb = ld.textbbox((0, 0), word, font=fm)
wx, wh = bb[2] - bb[0], bb[3] - bb[1]
ld.text((PCX - wx / 2 - bb[0], PCY - 60 - wh - bb[1]), word, font=fm, fill=(166, 140, 84, 255))
M = Image.new("RGBA", deck2.size, (0, 0, 0, 0)); md2 = ImageDraw.Draw(M)
md2.text((PCX - wx / 2 - bb[0], PCY - 60 - wh - bb[1]), word, font=fm, fill=(58, 58, 60, 255))
M = M.rotate(180, center=(PCX, PCY))


def felt(layer, seed):
    rng = np.random.default_rng(seed)
    a = np.asarray(layer).astype(float)
    n = rng.random(a.shape[:2])
    a[..., :3] *= (0.72 + 0.4 * n)[..., None]                 # fibres catch the light unevenly
    a[..., 3] *= (0.8 + 0.2 * rng.random(a.shape[:2]))
    return Image.fromarray(np.clip(a, 0, 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(0.6))


L, M = felt(L, 3), felt(M, 4)
deck2.paste(M, (0, 0), M); deck2.paste(L, (0, 0), L)
d2 = ImageDraw.Draw(deck2)
d2.ellipse((PCX - 12, PCY - 12, PCX + 12, PCY + 12), fill=(200, 200, 204))

# ---------- compose on the table ------------------------------------------------------
W, H = 1706, 960
table = deck_src.crop((0, 0, 240, 768)).resize((480, 960))
canvas = Image.new("RGB", (W, H))
for xx in range(0, W, 480):
    canvas.paste(table, (xx, 0))
canvas = canvas.filter(ImageFilter.GaussianBlur(1.2))
gap = 8
Hc = int((W - 20 - 2 * gap) / (2 * deck.width / deck.height + MW / MH))
s_d = Hc / deck.height
dw = int(deck.width * s_d)
mw = int(MW * Hc / MH)
gap = 8
total = 2 * dw + mw + 2 * gap
x0 = (W - total) // 2
yc = 34 + (H - 34 - Hc) // 2 - 40
canvas.paste(deck1.resize((dw, Hc), Image.LANCZOS), (x0, yc))
canvas.paste(mixer.resize((mw, Hc), Image.LANCZOS), (x0 + dw + gap, yc))
canvas.paste(deck2.resize((dw, Hc), Image.LANCZOS), (x0 + dw + mw + 2 * gap, yc))
cd = ImageDraw.Draw(canvas)
cd.rectangle((0, 0, W, 34), fill=(24, 24, 24))
try:
    fb = ImageFont.truetype("segoeuib.ttf", 14); fr = ImageFont.truetype("segoeui.ttf", 13)
except OSError:
    fb = fr = ImageFont.load_default()
cd.text((14, 8), "HARVESTA", font=fb, fill=(230, 230, 230))
for i, (lab, on) in enumerate((("Essential", 0), ("Extended", 0), ("Vinyl", 1))):
    bx = W // 2 - 150 + i * 104
    cd.rounded_rectangle((bx, 4, bx + 98, 30), 4, fill=(37, 59, 91) if on else (38, 38, 38), outline=(54, 54, 54))
    tw = cd.textlength(lab, font=fr)
    cd.text((bx + 49 - tw / 2, 9), lab, font=fr, fill=(68, 139, 246) if on else (200, 200, 200))
cd.text((W - 290, 9), "NFC reader: on   ·   Guests may DJ: on", font=fr, fill=(120, 120, 120))
canvas.save("hv108-vinyl-photo.png")
print("saved", canvas.size, "deck", dw, "mixer", mw, "x0", x0)
