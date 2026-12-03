"""HV-244: the exe/installer icon (app/assets/harvesta.ico) and the 256 px fallback PNG, made from the user's black mark by SCALING ONLY
(Lanczos; nothing redrawn, traced, recoloured or cropped). Master: reference/brand/new logo/4x/Artboard-1@4x.png (1100 px, black)."""
import hashlib, sys
from PIL import Image
SRC = "reference/brand/new logo/4x/Artboard-1@4x.png"
SIZES = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
img = Image.open(SRC).convert("RGBA")
assert img.size == (1100, 1100)
frames = [img.resize((s, s), Image.LANCZOS) for s in SIZES]
frames[-1].save("app/assets/harvesta-icon-256.png", optimize=True)
img.save("app/assets/harvesta.ico", format="ICO", sizes=[(s, s) for s in SIZES])  # Pillow scales the master to each size (Lanczos)
print("master sha256", hashlib.sha256(open(SRC, "rb").read()).hexdigest())
