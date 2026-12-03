"""Harvesta PRO brand pack, drawn from one set of shapes (redrawn from Gemini's design,
gemini002.jpg): a record with a cut-away quarter, label ring and spindle, a tone-arm, six bars
rising out of the cut-away (a waveform growing like a crop) and a sickle hugging the record.

The mark is a list of fill operations in order, each adding or cutting a shape. The same list
is written as an SVG mask and painted with Pillow, so the SVG and the PNGs always match.

    python -I make_brand.py      (writes into ./pack)
"""

import math
import os
import sys

from PIL import Image, ImageDraw, ImageFont

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "pack")

# ---- geometry (design units; the record's centre is P) --------------------------------------
P = (500.0, 520.0)
DISC_R = 300.0
LABEL_GAP_R = 140.0  # the white ring around the label
LABEL_R = 110.0
HOLE_R = 31.0
QUAD_CUT_X = -16.0  # the cut-away quarter starts this far left of the centre
BAR_X0, BAR_W, BAR_PITCH = 16.0, 28.0, 54.0
BAR_TOPS = [-298.0, -244.0, -195.0, -255.0, -311.0, -368.0]  # above the centre
# the sickle: hugs the record's lower right, a white gap away, pointed at both ends
SICKLE_IN = 316.0
SICKLE_T = 56.0
SICKLE_FROM, SICKLE_TO = math.radians(8.0), math.radians(115.0)
ARM_ANGLE = math.radians(135.0)
ARM_R, ARM_W, ARM_GAP = 430.0, 51.0, 21.0


def pt(r, a):
    return (P[0] + r * math.cos(a), P[1] + r * math.sin(a))


def arc_pts(r, a0, a1, n=180, c=P):
    return [(c[0] + r * math.cos(a0 + (a1 - a0) * i / n), c[1] + r * math.sin(a0 + (a1 - a0) * i / n)) for i in range(n + 1)]


def thick_line(a, r0, r1, w):
    """Rectangle along angle a from radius r0 to r1, w wide (square ends)."""
    dx, dy = math.cos(a), math.sin(a)
    nx, ny = -dy * w / 2, dx * w / 2
    x0, y0 = P[0] + dx * r0, P[1] + dy * r0
    x1, y1 = P[0] + dx * r1, P[1] + dy * r1
    return [(x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny), (x0 - nx, y0 - ny)]


def quarter_cut():
    """The record's top-right quarter, where the bars stand (from x = P + QUAD_CUT_X, above the
    centre)."""
    x = P[0] + QUAD_CUT_X
    r = DISC_R + 1
    a_top = -math.acos(QUAD_CUT_X / r)
    return [(x, P[1])] + arc_pts(r, a_top, 0.0) + [(P[0] + r, P[1])]


def sickle(n=240):
    """Between SICKLE_IN and a thickness that swells to SICKLE_T and back to a point."""
    angles = [SICKLE_FROM + (SICKLE_TO - SICKLE_FROM) * i / n for i in range(n + 1)]
    outer = [pt(SICKLE_IN + SICKLE_T * math.sin(math.pi * i / n) ** 0.85, a) for i, a in enumerate(angles)]
    inner = [pt(SICKLE_IN, a) for a in reversed(angles)]
    return outer + inner


# (op, kind, data): op is "add" or "cut"; kind circle (c, r) or poly [points]
def ops():
    out = [
        ("add", "circle", (P, DISC_R)),
        ("cut", "poly", quarter_cut()),
    ]
    for k, top in enumerate(BAR_TOPS):
        x = P[0] + BAR_X0 + k * BAR_PITCH
        out.append(("add", "poly", [(x, P[1] + top), (x + BAR_W, P[1] + top), (x + BAR_W, P[1]), (x, P[1])]))
    out += [
        ("add", "poly", sickle()),
        ("cut", "poly", thick_line(ARM_ANGLE, 0.0, ARM_R + 60.0, ARM_W + 2 * ARM_GAP)),
        ("add", "poly", thick_line(ARM_ANGLE, 0.0, ARM_R, ARM_W)),
        ("cut", "circle", (P, LABEL_GAP_R)),
        ("add", "circle", (P, LABEL_R)),
        ("cut", "circle", (P, HOLE_R)),
    ]
    return out


def bbox():
    """Bounds of everything added (cuts only remove)."""
    xs, ys = [], []
    for op, kind, d in ops():
        if op != "add":
            continue
        if kind == "circle":
            (cx, cy), r = d
            xs += [cx - r, cx + r]
            ys += [cy - r, cy + r]
        else:
            xs += [p[0] for p in d]
            ys += [p[1] for p in d]
    return min(xs), min(ys), max(xs), max(ys)


def square_frame(pad=0.06):
    """A square view box around the mark, centred, with `pad` of its side as margin."""
    x0, y0, x1, y1 = bbox()
    side = max(x1 - x0, y1 - y0) / (1 - 2 * pad)
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    return cx - side / 2, cy - side / 2, side


# ---- outputs -------------------------------------------------------------------------------


def svg(colour, pad=0.06):
    vx, vy, side = square_frame(pad)
    parts = []
    for op, kind, d in ops():
        fill = "#fff" if op == "add" else "#000"
        if kind == "circle":
            (cx, cy), r = d
            parts.append(f'<circle cx="{cx:.2f}" cy="{cy:.2f}" r="{r:.2f}" fill="{fill}"/>')
        else:
            pts = " ".join(f"{x:.2f},{y:.2f}" for x, y in d)
            parts.append(f'<polygon points="{pts}" fill="{fill}"/>')
    body = "\n    ".join(parts)
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vx:.2f} {vy:.2f} {side:.2f} {side:.2f}">
  <title>Harvesta PRO</title>
  <mask id="m" maskUnits="userSpaceOnUse" x="{vx:.2f}" y="{vy:.2f}" width="{side:.2f}" height="{side:.2f}">
    <rect x="{vx:.2f}" y="{vy:.2f}" width="{side:.2f}" height="{side:.2f}" fill="#000"/>
    {body}
  </mask>
  <rect x="{vx:.2f}" y="{vy:.2f}" width="{side:.2f}" height="{side:.2f}" fill="{colour}" mask="url(#m)"/>
</svg>
"""


def mask(size, pad=0.06, ss=4):
    """The mark's coverage (L image, 255 = ink) at size x size, supersampled ss times."""
    vx, vy, side = square_frame(pad)
    n = size * ss
    k = n / side
    m = Image.new("L", (n, n), 0)
    d = ImageDraw.Draw(m)
    for op, kind, data in ops():
        fill = 255 if op == "add" else 0
        if kind == "circle":
            (cx, cy), r = data
            d.ellipse([(cx - r - vx) * k, (cy - r - vy) * k, (cx + r - vx) * k, (cy + r - vy) * k], fill=fill)
        else:
            d.polygon([((x - vx) * k, (y - vy) * k) for x, y in data], fill=fill)
    return m.resize((size, size), Image.LANCZOS)


def mark_png(size, rgb, pad=0.06):
    m = mask(size, pad)
    im = Image.new("RGBA", (size, size), rgb + (0,))
    im.putalpha(m)
    return im


def tile(size):
    """App icon: the white mark on a rounded #161616 square. Small sizes get less margin."""
    ss = 4
    n = size * ss
    t = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    ImageDraw.Draw(t).rounded_rectangle([0, 0, n - 1, n - 1], radius=int(n * 0.2), fill=(0x16, 0x16, 0x16, 255))
    t = t.resize((size, size), Image.LANCZOS)
    pad = 0.12 if size >= 48 else 0.08
    m = mark_png(size, (255, 255, 255), pad)
    t.alpha_composite(m)
    return t


def font(names, px):
    for n in names:
        p = os.path.join(os.environ.get("WINDIR", r"C:\Windows"), "Fonts", n)
        if os.path.exists(p):
            return ImageFont.truetype(p, px)
    sys.exit(f"none of {names} found")


def lockup(height, bg=None):
    """Mark left of HARVESTA (semibold, white) PRO (light, grey)."""
    ss = 2
    h = height * ss
    semi = font(["seguisb.ttf", "segoeuib.ttf"], int(h * 0.42))
    light = font(["segoeuil.ttf", "segoeui.ttf"], int(h * 0.42))
    m = mark_png(h, (255, 255, 255), pad=0.04)
    gap = int(h * 0.16)
    tmp = ImageDraw.Draw(Image.new("RGBA", (1, 1)))
    w1 = tmp.textlength("HARVESTA", font=semi)
    w2 = tmp.textlength("PRO", font=light)
    space = h * 0.12
    width = int(h + gap + w1 + space + w2 + h * 0.08)
    im = Image.new("RGBA", (width, h), bg + (255,) if bg else (0, 0, 0, 0))
    im.alpha_composite(m, (0, 0))
    d = ImageDraw.Draw(im)
    x = h + gap
    d.text((x, h / 2), "HARVESTA", font=semi, fill=(255, 255, 255, 255), anchor="lm")
    d.text((x + w1 + space, h / 2), "PRO", font=light, fill=(160, 160, 160, 255), anchor="lm")
    return im.resize((width // ss, height), Image.LANCZOS)


def main():
    os.makedirs(OUT, exist_ok=True)
    for name, col in [("white", "#ffffff"), ("black", "#000000")]:
        with open(os.path.join(OUT, f"harvesta-mark-{name}.svg"), "w", encoding="utf-8") as f:
            f.write(svg(col))
    for size in (1024, 256, 64):
        mark_png(size, (255, 255, 255)).save(os.path.join(OUT, f"harvesta-mark-white-{size}.png"))
        mark_png(size, (0, 0, 0)).save(os.path.join(OUT, f"harvesta-mark-black-{size}.png"))
    sizes = [256, 128, 64, 48, 32, 24, 16]
    tiles = {s: tile(s) for s in sizes}
    tiles[256].save(os.path.join(OUT, "harvesta-icon-256.png"))
    tiles[256].save(os.path.join(OUT, "harvesta.ico"), sizes=[(s, s) for s in sizes], append_images=[tiles[s] for s in sizes[1:]])
    lockup(600).save(os.path.join(OUT, "harvesta-lockup-600.png"))
    lockup(600, bg=(0x16, 0x16, 0x16)).save(os.path.join(OUT, "harvesta-lockup-600-dark.png"))
    # a side-by-side check against Gemini's drawing
    ref = Image.open(os.path.join(os.path.dirname(OUT), "gemini002.jpg")).crop((716, 45, 992, 322)).resize((512, 512))
    ours = Image.new("RGBA", (512, 512), (255, 255, 255, 255))
    ours.alpha_composite(mark_png(512, (0, 0, 0), pad=0.1))
    sheet = Image.new("RGB", (1024, 512), "white")
    sheet.paste(ref, (0, 0))
    sheet.paste(ours.convert("RGB"), (512, 0))
    sheet.save(os.path.join(OUT, "compare-gemini-vs-redraw.png"))
    # what the app builds in (exe and window icon, splash, header)
    assets = os.path.join(os.path.dirname(OUT), "..", "..", "app", "assets")
    os.makedirs(assets, exist_ok=True)
    for f in ("harvesta.ico", "harvesta-icon-256.png", "harvesta-mark-white-256.png"):
        with open(os.path.join(OUT, f), "rb") as src, open(os.path.join(assets, f), "wb") as dst:
            dst.write(src.read())
    print("written to", OUT, "and app/assets")


if __name__ == "__main__":
    main()
