"""Small helper for writing FigCraft scripts (figcraft-cli run). Node ids in a new
document start at 2 and rise by one per created layer; Doc tracks them."""
import json, math

# Harvesta's own tokens, from app/src/widgets.rs, ui_deck.rs, ui_main.rs, ui_browser.rs (rc37-integration).
BG = "#0f0f0f"          # gaps between panels (window)
PANEL = "#181818"       # DECK_BG / BROWSER_BG
PANEL2 = "#262626"      # DECK_BLOCK_BG (button blocks)
PANEL3 = "#3c3c3c"      # KNOB_BODY
ROW = "#1f1f1f"         # DECK_ROW_BG
WAVE_BG = "#121212"     # WAVE_BG
LINE = "#363636"        # DECK_BTN_BORDER
DIVIDER = "#3a3a3a"     # DECK_DIVIDER
TXT = "#c8c8c8"         # TEXT
BRIGHT = "#e6e6e6"      # titles
DECK_TEXT = "#afafaf"   # DECK_TEXT
MUTED = "#787878"       # TEXT_DIM
DIM = "#5a5a5a"         # KEY_ARROW
ACCENT = "#448bf6"      # DECK_BLUE (lit buttons, hotcues)
SELECT = "#253b5b"      # SELECT_BLUE / LIST_SELECT
GOLD = "#e86e28"        # LETTER_ORANGE (deck letters)
FILTER = "#f08c14"      # INSERT_ORANGE: Trellis colour (it is an insert)
AMOUNT = "#00d690"      # FX_PATTERN_GREEN
ONOFF = "#6ba6ff"       # DECK_BLUE_HOVER
SETTING = "#fa7242"     # DECK_FOCUS
STEM = "#bdf164"        # LOOP_GREEN / DECK_LIME
REC = "#e6322b"         # RED
OK = "#78c850"          # OK
WAVE = "#c8323a"; WAVE_HI = "#3c6ad9"   # Harvesta's red/blue waveform look
KNOB_RING = "#474747"; KNOB_POINTER = "#d9d9d9"
FONT = "Segoe UI"       # Harvesta draws every label in Segoe UI Semibold
RADIUS = 2              # widgets.rs: CornerRadius 2 on buttons; panels are square
BTN_H = 31              # ui_deck.rs BTN_H


class Doc:
    def __init__(self, bg="#0b0b0b"):
        self.steps = []
        self.nid = 2
        self.steps.append({"command": "page.setBackground", "params": {"color": bg}})

    def _add(self, cmd, params):
        self.steps.append({"command": cmd, "params": params})
        i = self.nid
        self.nid += 1
        return i

    def frame(self, x, y, w, h, name, fill, parent=None, radius=0, stroke=None, clip=True):
        p = {"x": x, "y": y, "width": w, "height": h, "name": name, "props": {"fill": fill, "cornerRadius": min(radius, RADIUS), "clip": clip}}
        if stroke:
            p["props"].update({"stroke": stroke, "strokeWeight": 1, "strokeAlign": "inside"})
        if parent is not None:
            p["parent"] = parent
        return self._add("frame.create", p)

    def rect(self, parent, x, y, w, h, fill, name="rect", radius=0, opacity=None, stroke=None):
        props = {"fill": fill, "cornerRadius": min(radius, RADIUS)}
        if opacity is not None:
            props["opacity"] = opacity
        if stroke:
            props.update({"stroke": stroke, "strokeWeight": 1, "strokeAlign": "inside"})
        return self._add("shape.rectangle", {"x": x, "y": y, "width": w, "height": h, "parent": parent, "name": name, "props": props})

    def dot(self, parent, x, y, d, fill, name="dot", stroke=None):
        props = {"fill": fill}
        if stroke:
            props.update({"stroke": stroke, "strokeWeight": 2, "strokeAlign": "inside"})
        return self._add("shape.ellipse", {"x": x, "y": y, "width": d, "height": d, "parent": parent, "name": name, "props": props})

    def text(self, parent, x, y, s, size=12, color=TXT, weight="Regular", width=None, align="left"):
        wmap = {"Regular": "Semibold", "Medium": "Semibold", "SemiBold": "Semibold", "Semibold": "Semibold", "Bold": "Bold"}
        p = {"text": s, "x": x, "y": y, "props": {"fontSize": size, "fill": color, "fontFamily": FONT, "fontStyle": wmap.get(weight, "Semibold"), "textAlign": align}}
        if parent is not None:
            p["parent"] = parent
        if width:
            p["width"] = width
        return self._add("text.create", p)

    def line(self, parent, pts, color, name="line", weight=2.0):
        return self._add("vector.create", {"points": pts, "closed": False, "parent": parent, "name": name,
                                           "props": {"fill": "none", "stroke": color, "strokeWeight": weight, "strokeCap": "round", "strokeJoin": "round"}})

    def button(self, parent, x, y, w, h, label, fill=PANEL2, color=TXT, stroke=LINE, size=11, weight="Medium"):
        f = self.frame(x, y, w, h, "button " + label, fill, parent, radius=6, stroke=stroke)
        self.text(f, 0, (h - size * 1.25) / 2, label, size, color, weight, width=w, align="center")
        return f

    def knob(self, parent, x, y, d, value, color, label=None):
        """A round knob with an arc-like value bar under it."""
        self.dot(parent, x, y, d, PANEL3, "knob", stroke=KNOB_RING)
        a = -math.pi * 1.25 + value * math.pi * 1.5
        cx, cy, r = x + d / 2, y + d / 2, d / 2 - 4
        self.line(parent, [[cx, cy], [cx + r * math.cos(a), cy + r * math.sin(a)]], KNOB_POINTER, "pointer", 2)
        if label:
            self.text(parent, x - 10, y + d + 3, label, 9, MUTED, width=d + 20, align="center")

    def meter(self, parent, x, y, w, h, level, peak=None):
        self.rect(parent, x, y, w, h, "#15181c", "meter bg", radius=2)
        lh = h * level
        g = min(lh, h * 0.7)
        self.rect(parent, x, y + h - g, w, g, "#3fbf6a", "meter green", radius=2)
        if lh > h * 0.7:
            yl = min(lh, h * 0.9) - h * 0.7
            self.rect(parent, x, y + h * 0.3 - yl, w, yl, "#e0c04a", "meter yellow")
        if peak:
            self.rect(parent, x, y + h * (1 - peak), w, 2, TXT, "peak")

    def waveform(self, parent, x, y, w, h, seed, n=110, head=None, color=WAVE):
        bw = w / n
        for i in range(n):
            t = i / n
            env = 0.35 + 0.65 * (0.5 + 0.5 * math.sin(t * 9.0 + seed))
            a = env * (0.55 + 0.45 * abs(math.sin(i * 1.7 + seed)))
            bh = max(2, a * h)
            self.rect(parent, x + i * bw, y + (h - bh) / 2, max(1, bw - 1), bh, WAVE_HI if i % 8 == 0 else color, "wave")
        if head is not None:
            self.rect(parent, x + w * head, y - 4, 2, h + 8, "#ffffff", "playhead")

    def save(self, path):
        json.dump(self.steps, open(path, "w", encoding="utf-8"), ensure_ascii=False)
        print(path, len(self.steps), "steps")
