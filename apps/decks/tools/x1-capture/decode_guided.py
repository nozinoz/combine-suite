#!/usr/bin/env python3
"""Decode a guided X1 capture: the USB recording (usb-record.ps1) plus the guide's Next clicks
(x1-guide.ps1, <name>-markers.csv). Each step's window runs from the previous Next to this one,
so what changed on which X1 in that window is the control the step names.

    python -I decode_guided.py <name>-usbpcap2.pcap <name>-markers.csv [out.json]

Prints a table per step and writes a JSON map: control -> button bit / knob word / encoder
nibble (and its direction), per unit, with the LEDs that changed while it was pressed.
Uses decode_x1.py for reading the capture and the 24-byte reports. Stdlib only.
"""
import csv
import json
import os
import re
import sys
from collections import Counter, defaultdict
from datetime import datetime, timezone

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import decode_x1 as dx  # noqa: E402

X1_VID, X1_PID = 0x17CC, 0x2305
REPORT_EP, CMD_EP = 4, 1


def short_label(text):
    """Guide step text -> a short control name ("LEFT FX ON", "LEFT knob DRY/WET", ...)."""
    t = text
    m = re.match(r"(LEFT|RIGHT) half, FX section: press (.+?) once", t)
    if m:
        return f"{m[1]} {m[2]}"
    m = re.match(r"(LEFT|RIGHT) half: press (FX ASSIGN \d) once", t)
    if m:
        return f"{m[1]} {m[2]}"
    m = re.match(r"(LEFT|RIGHT) half, bottom block: press (.+?) once", t)
    if m:
        return f"{m[1]} {m[2]}"
    m = re.match(r"(LEFT|RIGHT) half: PUSH the (\w+) encoder", t)
    if m:
        return f"{m[1]} {m[2]} push"
    m = re.match(r"(LEFT|RIGHT) half: turn knob (\S+) fully", t)
    if m:
        return f"{m[1]} knob {m[2]}"
    m = re.match(r"(LEFT|RIGHT) half: turn the (\w+) encoder", t)
    if m:
        return f"{m[1]} {m[2]} turn"
    if t.startswith("Centre: press SHIFT"):
        return "SHIFT"
    if t.startswith("Centre: press HOTCUE once (HOTCUE mode on)"):
        return "HOTCUE (on)"
    if t.startswith("Centre: press HOTCUE once more"):
        return "HOTCUE (off)"
    if t.startswith("HOLD SHIFT") and "LEFT PLAY" in t:
        return "SHIFT + LEFT PLAY"
    if t.startswith("HOLD SHIFT") and "LEFT SYNC" in t:
        return "SHIFT + LEFT SYNC"
    if t.startswith("Press HOTCUE once (mode on). Then press LEFT IN"):
        return "HOTCUE mode: LEFT IN, LEFT OUT"
    return t[:60]


def utc_epoch(s):
    return datetime.strptime(s, "%Y-%m-%dT%H:%M:%S.%f").replace(tzinfo=timezone.utc).timestamp()


def read_markers(path):
    rows = list(csv.DictReader(open(path, newline="", encoding="ascii", errors="replace")))
    # the last 'next' of each step closes its window (a redo or back reopens it)
    steps = []
    for r in rows:
        if r["action"] != "next":
            continue
        steps.append({"step": int(r["step"]), "unit": r["unit"], "text": r["label"], "end": utc_epoch(r["utc"])})
    # keep the last 'next' per step number, in time order
    last = {}
    for s in steps:
        last[s["step"]] = s
    out = sorted(last.values(), key=lambda s: s["end"])
    for i, s in enumerate(out):
        s["start"] = out[i - 1]["end"] if i else s["end"] - 60.0
        s["label"] = short_label(s["text"])
    return out


def led_frames(packets, key, t0):
    """(absolute t, 31 LED values) for each 0x0C command to unit `key`."""
    out = []
    for p in packets:
        if (p.bus, p.dev) == key and p.ep == CMD_EP and not p.is_in and p.data[:1] == b"\x0c":
            out.append((p.t + t0, list(p.data[1:32])))
    return out


def summarise(evs):
    """Events in a window -> what changed: buttons (bit: presses), encoders, knobs."""
    btn = Counter(e.idx for e in evs if e.kind == "btn" and e.delta > 0)
    enc = defaultdict(list)
    for e in evs:
        if e.kind == "enc":
            enc[e.idx].append(e.delta)
    knob = defaultdict(list)
    for e in evs:
        if e.kind == "knob":
            knob[e.idx].append(e.val)
    return btn, enc, knob


def main(argv):
    if len(argv) < 3:
        sys.exit(__doc__)
    cap, mark = argv[1], argv[2]
    out_json = argv[3] if len(argv) > 3 else None
    with open(cap, "rb") as f:
        packets, devices, _traffic, t0, _n = dx.load_capture(f)
    units = sorted(k for k, d in devices.items() if (d.vid, d.pid) == (X1_VID, X1_PID))
    dx.resolve_serials(devices, dx.KNOWN_SERIALS)
    names = {k: (devices[k].serial or f"addr{k[1]}") for k in units}
    events = {}
    leds = {}
    for k in units:
        reps = [(p.t + t0, p.data) for p in packets if (p.bus, p.dev) == k and p.ep == REPORT_EP and p.is_in and len(p.data) >= dx.REPORT_MIN]
        events[k], _ = dx.decode_reports(reps)
        leds[k] = led_frames(packets, k, t0)
    steps = read_markers(mark)
    print(f"Units: " + ", ".join(f"{names[k]} (addr {k[1]}, {len(events[k])} events, {len(leds[k])} LED frames)" for k in units))
    print(f"Steps: {len(steps)}; capture starts {datetime.fromtimestamp(t0, timezone.utc):%H:%M:%S} UTC\n")

    result = defaultdict(dict)      # unit name -> control -> finding
    which = {}                      # guide unit text -> serial
    problems = []
    for s in steps:
        found = []
        for k in units:
            w = [e for e in events[k] if s["start"] < e.t <= s["end"]]
            if not w:
                continue
            btn, enc, knob = summarise(w)
            parts = []
            f = {}
            if btn:
                parts.append("buttons " + ", ".join(f"bit {b} x{n}" for b, n in sorted(btn.items())))
                f["bits"] = sorted(btn)
            for j, ds in sorted(enc.items()):
                parts.append(f"encoder {j}: {len(ds)} steps, net {sum(ds):+d}, first {ds[0]:+d}")
                f.setdefault("encoders", {})[j] = {"steps": len(ds), "net": sum(ds), "first": ds[0]}
            for wd, vs in sorted(knob.items()):
                if max(vs) - min(vs) >= 1500:
                    parts.append(f"knob word {wd}: {min(vs)}..{max(vs)}")
                    f.setdefault("knobs", {})[wd] = [min(vs), max(vs)]
            # LEDs that changed in this window (0x0C frames)
            fr = [v for t, v in leds[k] if s["start"] < t <= s["end"] + 0.3]
            before = [v for t, v in leds[k] if t <= s["start"]]
            if fr and before:
                ch = sorted({i for v in fr for i in range(31) if v[i] != before[-1][i]})
                if ch:
                    f["leds_changed"] = ch
                    parts.append(f"LEDs changed {ch}")
            if parts:
                found.append((k, parts, f))
        units_hit = [names[k] for k, _, _ in found]
        line = f"{s['step']:3d} {s['label'][:34]:34s} "
        if not found:
            line += "-"
        for k, parts, f in found:
            line += f"[{names[k]}] " + "; ".join(parts) + "  "
            if s["unit"] != "-" and f:
                which.setdefault(s["unit"], Counter())[names[k]] += 1
                result[names[k]][s["label"]] = f
        print(line)
        if s["unit"] != "-" and len(found) != 1:
            problems.append(f"step {s['step']} {s['label']}: {len(found)} units changed ({', '.join(units_hit) or 'none'})")
    print("\nGuide units:")
    for u, c in which.items():
        print(f"  {u} -> {c.most_common(1)[0][0]}  ({dict(c)})")
    if problems:
        print("\nCheck these steps:")
        for p in problems:
            print("  " + p)
    if out_json:
        json.dump({"units": {names[k]: {"address": k[1]} for k in units}, "guide_units": {u: c.most_common(1)[0][0] for u, c in which.items()},
                   "controls": result}, open(out_json, "w"), indent=1)
        print(f"\nWrote {out_json}")


if __name__ == "__main__":
    main(sys.argv)
