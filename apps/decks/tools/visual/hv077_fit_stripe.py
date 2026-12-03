import numpy as np, csv, colorsys, sys   # HV-077: fits the stripe band weighting to the Traktor overview of the same track (see the hv077_dump_stripe test)
from PIL import Image

R = "C:/Claude/ArtCraft/Harvesta/.claude/worktrees/hv064-pixel-gaps-1f0dfd/"
rows = list(csv.reader(open(R + "app/target/hv077/stripe.csv")))[1:]
A = np.array(rows, float)           # height, low, mid, high
H, B = A[:, 0], A[:, 1:]
N = len(A)
MODE = sys.argv[1] if len(sys.argv) > 1 else "spectrum"
LEGACY = len(sys.argv) > 2 and sys.argv[2] == "legacy"   # the earlier pipeline: HSV floors s 0.4 / v 0.3 (dump it with HV077_PATH=legacy)
img = np.asarray(Image.open(R + f"reference/visual/hv077/demuja-traktor-{MODE}.png").convert("RGB")).astype(float)
X0, X1, Y0, Y1 = 46, 1728, 354, 385
PLAY = 1046
cols = []
for x in range(X0, X1):
    col = img[Y0:Y1, x]
    m = col.max(1) > 70
    if m.sum() < 2:
        cols.append(None)
        continue
    cols.append(np.median(col[m], axis=0))
xs = np.arange(X0, X1)
frac = (xs - 42) / (1730 - 42)
use = [i for i, x in enumerate(xs) if x > PLAY + 6 and cols[i] is not None]
T = np.array([cols[i] for i in use])
# raw band means per overview column
lo_i = (frac[use] * N).astype(int)
hi_i = np.minimum(((frac[use] + 1 / (X1 - X0)) * N).astype(int) + 1, N)
Bx = np.array([B[a:b].mean(0) if b > a else B[min(a, N - 1)] for a, b in zip(lo_i, hi_i)])


def hsv_floors(rgb):
    out = np.zeros_like(rgb)
    for i, (r, g, b) in enumerate(rgb):
        if LEGACY:       # HSV with floors s >= 0.4, v >= 0.3, x2
            h, sat, v = colorsys.rgb_to_hsv(r, g, b)
            out[i] = colorsys.hsv_to_rgb(h, max(sat, 0.4), max(v, 0.3))
        else:            # Traktor: RGB -> HSL, floors L >= 0.4 and S >= 0.3, HSV maths with V = L, x2
            h, l, sat = colorsys.rgb_to_hls(r, g, b)
            if max(r, g, b) - min(r, g, b) < 1e-4:
                h, sat = 0.0, 0.0
            out[i] = colorsys.hsv_to_rgb(h, max(sat, 0.3), max(l, 0.4))
    return np.clip(out * 2.0, 0, 1)


def mode_fn(mode, c):
    r, g, b = [np.clip(c[:, k], 0.01, 1.0) for k in range(3)]
    u = 1 / (r + 0.01 + g)
    r1, g1 = r * u, g * u
    if mode == "ultraviolet":
        o = np.stack([0.072 * g1 + 0.324 * b, 1.2 * (0.47 * b + g1), 0.924 * r1 + 1.164 * g1 + 1.152 * b], 1)
    elif mode == "infrared":
        o = np.stack([1.2 * (r1 + g1 + 0.78 * b), 0.492 * r1 + 0.744 * g1 + 0.792 * b, 0.156 * r1 + 0.624 * b], 1)
    elif mode == "x-ray":
        v = 0.588 * r1 + 0.852 * g1 + 0.66 * b
        o = np.stack([v, v, v], 1)
    else:
        o = np.stack([r, g, b], 1)
    return np.floor(np.clip(o, 0, 0.9999) * 8) / 7


NORMG = np.array([1.8832, 2.3474, 0.5040])


def model(gains, normmode):
    w = B * np.array(gains)                         # all columns, weighted
    M = w.max(0)
    if normmode == "max":
        norm = (M * NORMG).max()
        scale = 1.0
    elif normmode == "perband":                     # each band by its own maximum
        norm = 1.0
        scale = 1.0 / M
    else:
        norm = (M * NORMG).min()
        scale = 1.0
    c = Bx * np.array(gains) * scale / norm
    return mode_fn(MODE, hsv_floors(np.clip(c, 0, None))) * 255


def err(gains, normmode):
    P = model(gains, normmode)
    return np.abs(P - T).mean()


best = {}
grid = [0.1, 0.15, 0.2, 0.3, 0.4, 0.5, 0.7, 1.0, 1.4, 2.0, 3.0]
for nm in ("max", "perband", "min"):
    res = min(((err((gl, gm, gh), nm), (gl, gm, gh)) for gl in (0.5, 1.0, 2.0, 3.0, 4.0) for gm in grid for gh in grid), key=lambda t: t[0])
    base = err((1, 1, 1), nm)
    print(MODE, nm, "base (1,1,1) err", round(base, 1), "best", round(res[0], 1), "gains", res[1])

print("--- fixed candidates (max norm)")
for g in [(1,1,1),(1,0.5,2),(1,0.4,1.5),(1,0.3,1.5),(1.5,0.5,2),(1,0.5,1),(2,0.5,2),(1,0.25,2)]:
    print(MODE, g, round(err(g,"max"),1))
print("--- single changes")
for g in [(1,0.1,1),(1,0.1,0.5),(2,0.1,1),(1,0.2,1),(4,0.1,1),(1,0.1,2)]:
    print(MODE, g, round(err(g,"max"),1))
