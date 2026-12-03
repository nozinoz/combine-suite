#!/usr/bin/env python3
"""Decode a USBPcap capture of Traktor driving two Kontrol X1 MK1 units.

Run on the mini PC:   python -I decode_x1.py CAPTURE.pcapng

Reads classic pcap or pcapng files whose link type is USBPcap (249). Stdlib only.

What it does
  1. Finds the X1 units (VID 0x17CC / PID 0x2305) from their GET_DESCRIPTOR
     responses, with the iSerialNumber string. If the capture holds no
     descriptors it falls back to the bulk EP4 traffic per device address and
     names the units by the order in which they were exercised (KOQMMTS7 first).
  2. Decodes the EP4 IN reports (full state every time) into a timeline of
     changes: button bit pressed / released, encoder counter deltas, knob word
     values (jitter filtered).
  3. Decodes EP1 OUT commands (0x0C LED frames as 31 values, 0x0B, 0x01, others
     as hex).
  4. Splits each unit's activity into bursts at the 5 s idle markers, aligns
     them with the fixed action script in CAPTURE.md (SCRIPT below), and
     assigns every changed bit / word / nibble to a control ID.
  5. Writes a report, a JSON fragment for x1mk1-map.json and the LED frames
     per phase (startup, SHIFT, HOTCUE).

The fixed script lives in SCRIPT. `python -I decode_x1.py --print-script`
prints it as the Markdown that CAPTURE.md embeds; the unit tests keep the two
in step.
"""

import argparse
import bisect
import json
import os
import struct
import sys
from collections import Counter, OrderedDict, defaultdict, namedtuple

LINKTYPE_USBPCAP = 249
X1_VID, X1_PID = 0x17CC, 0x2305
REPORT_EP = 4
CMD_EP = 1
REPORT_MIN = 24
N_BUTTON_BITS = 40
N_KNOBS = 8
N_ENCODERS = 4

KNOB_HYST = 24          # ignore knob changes smaller than this (ADC jitter, of 4096)
KNOB_MOVE = 256         # a knob counts as "moved" in a burst if it spans this much
ENC_MOVE = 3            # an encoder counts as "turned" if it moved this many steps
DEFAULT_GAP = 4.0       # seconds with no input that separates two groups
GAP_TRIES = (4.0, 3.5, 4.5, 3.0, 5.0, 2.8, 5.5, 6.5, 8.0)
KNOWN_SERIALS = ("KOQMMTS7", "MX0P8RO2")   # first = exercised first in CAPTURE.md

LED_NAMES = (
    ["FX B 3", "FX B 2", "FX B 1", "FX B ON"]
    + ["FX A 3", "FX A 2", "FX A 1", "FX A ON"]
    + ["Deck B " + n for n in ("SYNC", "PLAY", "CUP/REL", "CUE/ABS", "BEAT>", "<BEAT", "OUT", "IN")]
    + ["Deck A " + n for n in ("OUT", "IN", "BEAT>", "<BEAT", "CUP/REL", "CUE/ABS", "SYNC", "PLAY")]
    + ["Deck A FX1", "Deck A FX2", "Deck B FX1", "Deck B FX2", "HOTCUE", "SHIFT white", "SHIFT green"]
)

TRANSFER_NAMES = {0: "iso", 1: "intr", 2: "ctrl", 3: "bulk", 0xFE: "irp-info"}


class CaptureError(Exception):
    pass


# ---------------------------------------------------------------------------
# The fixed action script (must match CAPTURE.md)
# ---------------------------------------------------------------------------

Group = namedtuple("Group", "gid round kind title items nbits note")
# kind: buttons | knobs | encoders
# items: [(control_id, instruction)]. For cross-check groups (assign=False) the
# control ids refer to controls already assigned by an earlier group.

_FX_BUTTONS = [("fx.on", "FX section: button ON"), ("fx.btn1", "FX section: button 1"),
               ("fx.btn2", "FX section: button 2"), ("fx.btn3", "FX section: button 3")]
_ASSIGN = [("assign.fx1", "FX ASSIGN row: button 1"), ("assign.fx2", "FX ASSIGN row: button 2")]
_TRANSPORT = [("transport.in", "bottom block, row 1 left: IN"),
              ("transport.out", "bottom block, row 1 right: OUT"),
              ("transport.beat_back", "bottom block, row 2 left: BEAT <"),
              ("transport.beat_fwd", "bottom block, row 2 right: BEAT >"),
              ("transport.cue", "bottom block, row 3 left: CUE / REL"),
              ("transport.cup", "bottom block, row 3 right: CUP / ABS"),
              ("transport.play", "bottom block, row 4 left: PLAY"),
              ("transport.sync", "bottom block, row 4 right: SYNC")]
_PUSHES = [("browse.push", "BROWSE encoder: push it down like a button"),
           ("loop.push", "LOOP encoder: push it down like a button")]
_KNOBS = [("fx.drywet", "FX section: DRY/WET knob"), ("fx.knob1", "FX section: knob 1"),
          ("fx.knob2", "FX section: knob 2"), ("fx.knob3", "FX section: knob 3")]
_ENCODERS = [("browse.turn", "BROWSE encoder"), ("loop.turn", "LOOP encoder")]


def _side(side, rows):
    return [(side + "." + cid, side.upper() + " half, " + text) for cid, text in rows]


def build_script():
    groups = []

    def add(round_, kind, title, items, nbits=None, note=""):
        groups.append(Group(len(groups) + 1, round_, kind, title, items,
                            nbits if nbits is not None else len(items), note))

    for side in ("left", "right"):
        S = side.upper()
        add(1, "buttons", S + " half, FX buttons", _side(side, _FX_BUTTONS))
        add(1, "buttons", S + " half, FX ASSIGN buttons", _side(side, _ASSIGN))
        add(1, "buttons", S + " half, bottom block of 8 buttons", _side(side, _TRANSPORT))
        add(1, "buttons", S + " half, push the two encoders", _side(side, _PUSHES))
    add(1, "buttons", "Centre: SHIFT and HOTCUE",
        [("shift", "SHIFT: press and release once"),
         ("hotcue", "HOTCUE: press and release once (HOTCUE mode turns on)"),
         ("hotcue", "HOTCUE: press and release again (HOTCUE mode turns off)")],
        nbits=2, note="SHIFT and HOTCUE are never pressed together.")
    for side in ("left", "right"):
        S = side.upper()
        add(2, "knobs", S + " half, the four FX knobs", _side(side, _KNOBS),
            )
    for side in ("left", "right"):
        S = side.upper()
        add(3, "encoders", S + " half, turn the two encoders",
            _side(side, [("browse.turn", "BROWSE encoder"), ("loop.turn", "LOOP encoder")]),
            )
    add(4, "buttons", "SHIFT held while pressing three buttons",
        [("shift", "Press and HOLD SHIFT (keep holding until the last line of this group)"),
         ("left.transport.play", "While holding SHIFT: press and release LEFT PLAY"),
         ("left.transport.sync", "While holding SHIFT: press and release LEFT SYNC"),
         ("left.transport.cue", "While holding SHIFT: press and release LEFT CUE / REL"),
         ("shift", "Let go of SHIFT")], nbits=4,
        note="Hold SHIFT for about 2 s before the first press and 2 s after the last press.")
    add(5, "buttons", "HOTCUE toggled, with three buttons pressed in HOTCUE mode",
        [("hotcue", "Press and release HOTCUE (HOTCUE mode on); wait 2 s hands off"),
         ("left.transport.in", "In HOTCUE mode: press and release LEFT IN"),
         ("left.transport.out", "In HOTCUE mode: press and release LEFT OUT"),
         ("left.transport.beat_back", "In HOTCUE mode: press and release LEFT BEAT <"),
         ("hotcue", "Press and release HOTCUE again (HOTCUE mode off)")], nbits=4)
    return groups


SCRIPT = build_script()
ASSIGNING_KINDS_UNTIL = 9      # groups 1..9 assign buttons; 10..13 assign knobs / encoders
CROSS_CHECK_GIDS = (14, 15)
ROUND_TITLES = {1: "Round 1: every button once",
                2: "Round 2: the eight knobs",
                3: "Round 3: the four encoders (turning)",
                4: "Round 4: SHIFT held",
                5: "Round 5: HOTCUE toggled"}


def script_control_ids():
    ids = []
    for g in SCRIPT:
        if g.gid in CROSS_CHECK_GIDS:
            continue
        for cid, _ in g.items:
            if cid not in ids:
                ids.append(cid)
    return ids


_HOW = {
    "buttons": "Press and release each button once, about 2 seconds apart, in this order:",
    "knobs": "One knob at a time, in this order. Move it fully left, slowly (about 3 s) to fully right, "
             "slowly back to fully left. Rest about 2 s before the next knob:",
    "encoders": "One encoder at a time, in this order. One full turn clockwise, rest 2 s, one full turn "
                "anticlockwise. Do not push it:",
}


def script_markdown():
    """The numbered step list that CAPTURE.md embeds, one block per round."""
    out = []
    n = 0
    last_round = None
    total = len(SCRIPT)
    for g in SCRIPT:
        if g.round != last_round:
            out.append("")
            out.append("#### " + ROUND_TITLES[g.round])
            last_round = g.round
        out.append("")
        out.append("**Group %d of %d: %s**" % (g.gid, total, g.title))
        out.append("")
        if g.gid not in (9,) + CROSS_CHECK_GIDS:
            out.append(_HOW[g.kind])
            out.append("")
        for _cid, text in g.items:
            n += 1
            out.append("%d. %s" % (n, text))
        if g.note:
            out.append("")
            out.append("Note: " + g.note)
        out.append("")
        out.append("Then **5 seconds hands off** (count \"one, two, three, four, five\").")
    return "\n".join(out).strip() + "\n"


# ---------------------------------------------------------------------------
# Reading captures
# ---------------------------------------------------------------------------

def _parse_opts(buf, endian):
    out = {}
    i = 0
    while i + 4 <= len(buf):
        code, ln = struct.unpack_from(endian + "HH", buf, i)
        i += 4
        if code == 0:
            break
        out[code] = buf[i:i + ln]
        i += (ln + 3) & ~3
    return out


def _iter_pcapng(f):
    endian = "<"
    ifaces = []   # (linktype, seconds per tick)
    while True:
        hdr = f.read(8)
        if len(hdr) < 8:
            return
        if hdr[:4] == b"\x0a\x0d\x0d\x0a":
            magic = f.read(4)
            if magic == b"\x4d\x3c\x2b\x1a":
                endian = "<"
            elif magic == b"\x1a\x2b\x3c\x4d":
                endian = ">"
            else:
                raise CaptureError("pcapng section header has a bad byte-order magic")
            total = struct.unpack(endian + "I", hdr[4:8])[0]
            if total < 12:
                raise CaptureError("pcapng section header too short")
            f.read(total - 12)
            ifaces = []
            continue
        btype, total = struct.unpack(endian + "II", hdr)
        if total < 12 or total % 4:
            raise CaptureError("pcapng block with an impossible length (%d)" % total)
        body = f.read(total - 8)
        if len(body) < total - 8:
            return      # truncated file (capture still being written): stop quietly
        data = body[:-4]
        if btype == 1:                                  # Interface Description
            linktype = struct.unpack_from(endian + "H", data, 0)[0]
            opts = _parse_opts(data[8:], endian)
            res = 1e-6
            if 9 in opts and opts[9]:
                v = opts[9][0]
                res = 2.0 ** -(v & 0x7F) if v & 0x80 else 10.0 ** -v
            ifaces.append((linktype, res))
        elif btype == 6:                                # Enhanced Packet
            iface, th, tl, cap, _orig = struct.unpack_from(endian + "IIIII", data, 0)
            lt, res = ifaces[iface] if iface < len(ifaces) else (None, 1e-6)
            yield ((th << 32 | tl) * res, lt, data[20:20 + cap])
        elif btype == 3:                                # Simple Packet
            orig = struct.unpack_from(endian + "I", data, 0)[0]
            lt = ifaces[0][0] if ifaces else None
            yield (0.0, lt, data[4:4 + min(orig, len(data) - 4)])


def _iter_pcap(f, magic):
    table = {b"\xd4\xc3\xb2\xa1": ("<", 1e-6), b"\xa1\xb2\xc3\xd4": (">", 1e-6),
             b"\x4d\x3c\xb2\xa1": ("<", 1e-9), b"\xa1\xb2\x3c\x4d": (">", 1e-9)}
    endian, res = table[magic]
    gh = f.read(20)
    if len(gh) < 20:
        return
    linktype = struct.unpack(endian + "I", gh[16:20])[0]
    while True:
        rh = f.read(16)
        if len(rh) < 16:
            return
        sec, frac, incl, _orig = struct.unpack(endian + "IIII", rh)
        data = f.read(incl)
        if len(data) < incl:
            return
        yield (sec + frac * res, linktype, data)


def iter_records(f):
    """Yield (seconds, linktype, bytes) from a pcap or pcapng stream."""
    magic = f.read(4)
    f.seek(0)
    if magic == b"\x0a\x0d\x0d\x0a":
        return _iter_pcapng(f)
    if magic in (b"\xd4\xc3\xb2\xa1", b"\xa1\xb2\xc3\xd4", b"\x4d\x3c\xb2\xa1", b"\xa1\xb2\x3c\x4d"):
        f.read(4)
        return _iter_pcap(f, magic)
    raise CaptureError("not a pcap or pcapng file (first bytes %s)" % magic.hex())


# ---------------------------------------------------------------------------
# USBPcap packets
# ---------------------------------------------------------------------------

_HDR = struct.Struct("<HQIHBHHBBI")      # 27 bytes: USBPCAP_BUFFER_PACKET_HEADER
HDR_LEN = _HDR.size


class Pkt(object):
    __slots__ = ("t", "irp", "status", "func", "info", "bus", "dev", "ep", "is_in",
                 "ttype", "stage", "data", "dlen")


def parse_usbpcap(ts, rec):
    if len(rec) < HDR_LEN:
        return None
    hlen, irp, status, func, info, bus, dev, epb, ttype, dlen = _HDR.unpack_from(rec, 0)
    if hlen < HDR_LEN or hlen > len(rec):
        return None
    p = Pkt()
    p.t, p.irp, p.status, p.func, p.info = ts, irp, status, func, info
    p.bus, p.dev, p.ep, p.is_in, p.ttype = bus, dev, epb & 0x0F, bool(epb & 0x80), ttype
    p.stage = rec[HDR_LEN] if (ttype == 2 and hlen > HDR_LEN) else None
    p.dlen = dlen
    p.data = bytes(rec[hlen:hlen + dlen]) if ttype != 0 else b""
    return p


class Device(object):
    def __init__(self, key):
        self.key = key
        self.vid = self.pid = None
        self.serial_idx = None
        self.strings = {}
        self.serial = None
        self.serial_src = None
        self.control = []        # (t, setup tuple, response bytes)


def _utf16(desc):
    n = min(desc[0], len(desc)) if desc else 0
    return desc[2:n].decode("utf-16-le", "replace").rstrip("\x00") if n >= 2 else ""


def norm_serial(s):
    s = s.strip().strip("\x00").upper()
    if s.startswith("SN-"):
        s = s[3:]
    return s.rstrip("_ ")


def _setup(b):
    return struct.unpack("<BBHHH", b[:8])      # bm, bRequest, wValue, wIndex, wLength


def _get_descriptor_response(dev, setup, resp):
    bm, req, wv, _wi, _wl = setup
    if not (bm & 0x80 and req == 6 and resp):
        return
    dtype, idx = wv >> 8, wv & 0xFF
    if dtype == 1 and len(resp) >= 18 and resp[1] == 1:
        dev.vid, dev.pid = struct.unpack_from("<HH", resp, 8)
        dev.serial_idx = resp[16]
    elif dtype == 3 and idx != 0 and len(resp) >= 2 and resp[1] == 3:
        dev.strings[idx] = _utf16(resp)


def load_capture(f):
    """Return (packets, devices, traffic, t0, n_records)."""
    packets = []
    devices = {}
    traffic = OrderedDict()
    pending = {}
    last_setup = {}
    t0 = None
    n = 0
    for ts, lt, rec in iter_records(f):
        if lt != LINKTYPE_USBPCAP:
            continue
        n += 1
        p = parse_usbpcap(ts, rec)
        if p is None:
            continue
        if t0 is None:
            t0 = ts
        p.t = ts - t0
        k = (p.bus, p.dev, p.ep, p.is_in, p.ttype)
        row = traffic.setdefault(k, [0, 0, 1 << 30, 0])
        row[0] += 1
        row[1] += p.dlen
        if p.dlen:
            row[2] = min(row[2], p.dlen)
            row[3] = max(row[3], p.dlen)
        if p.ttype == 0:
            continue
        key = (p.bus, p.dev)
        dev = devices.setdefault(key, Device(key))
        if p.ttype == 2:
            data = p.data
            host_to_dev_req = not (p.info & 1)
            if (p.stage == 0 or (p.stage is None and host_to_dev_req)) and len(data) >= 8 \
                    and data[0] in (0x00, 0x80, 0x21, 0xA1, 0x40, 0xC0, 0x01, 0x81, 0x02, 0x82, 0x20, 0xA0, 0x41, 0xC1):
                s = _setup(data)
                pending[p.irp] = s
                last_setup[key] = s
                if len(data) > 8:
                    _get_descriptor_response(dev, s, data[8:])
                dev.control.append((p.t, s, data[8:]))
                continue
            if data and (p.info & 1 or p.stage in (1, 3)):
                s = pending.get(p.irp) or last_setup.get(key)
                if s:
                    _get_descriptor_response(dev, s, data)
                    dev.control.append((p.t, s, data))
                continue
        packets.append(p)
    return packets, devices, traffic, t0 or 0.0, n


def resolve_serials(devices, known):
    for dev in devices.values():
        if dev.serial_idx and dev.serial_idx in dev.strings:
            dev.serial = norm_serial(dev.strings[dev.serial_idx])
            dev.serial_src = "serial string in descriptor"
        else:
            for s in dev.strings.values():
                ns = norm_serial(s)
                for k in known:
                    if k in ns:
                        dev.serial, dev.serial_src = k, "string descriptor"
        if dev.serial:
            for k in known:
                if k in dev.serial:
                    dev.serial = k


# ---------------------------------------------------------------------------
# Report decoding
# ---------------------------------------------------------------------------

Ev = namedtuple("Ev", "t kind idx val delta")
# btn : idx = bit 0..39, val = raw bit, delta = +1 pressed / -1 released
# enc : idx = nibble 0..3, val = new counter, delta = signed step (+ = counter up)
# knob: idx = word 0..7, val = new value, delta = change since last accepted value


def decode_reports(reports, hyst=KNOB_HYST):
    """reports: [(t, bytes)] -> (events, stats)"""
    flags_hist = Counter(r[0] for _, r in reports if len(r) >= REPORT_MIN)
    honor = any(f & 7 for f in flags_hist)
    events = []
    last_btn = base_btn = last_enc = None
    acc = [None] * N_KNOBS
    kmin = [None] * N_KNOBS
    kmax = [None] * N_KNOBS
    suppressed = 0
    for t, b in reports:
        if len(b) < REPORT_MIN:
            continue
        f = b[0]
        if (not honor) or (f & 3):
            btn = b[1] | b[2] << 8 | b[3] << 16 | b[4] << 24 | b[5] << 32
            enc = [b[6] & 15, b[6] >> 4, b[7] & 15, b[7] >> 4]
            if last_btn is None:
                last_btn = base_btn = btn
                last_enc = enc
            else:
                if btn != last_btn:
                    diff = btn ^ last_btn
                    for bit in range(N_BUTTON_BITS):
                        if diff >> bit & 1:
                            v = btn >> bit & 1
                            pressed = v != (base_btn >> bit & 1)
                            events.append(Ev(t, "btn", bit, v, 1 if pressed else -1))
                    last_btn = btn
                for j in range(N_ENCODERS):
                    if enc[j] != last_enc[j]:
                        d = (enc[j] - last_enc[j]) & 15
                        if d >= 8:
                            d -= 16
                        events.append(Ev(t, "enc", j, enc[j], d))
                last_enc = enc
        if (not honor) or (f & 4):
            for w in range(N_KNOBS):
                v = b[8 + 2 * w] << 8 | b[9 + 2 * w]
                kmin[w] = v if kmin[w] is None else min(kmin[w], v)
                kmax[w] = v if kmax[w] is None else max(kmax[w], v)
                if acc[w] is None:
                    acc[w] = v
                elif abs(v - acc[w]) >= hyst:
                    events.append(Ev(t, "knob", w, v, v - acc[w]))
                    acc[w] = v
                elif v != acc[w]:
                    suppressed += 1
    stats = {"reports": len(reports), "flags": dict(flags_hist), "honor_flags": honor,
             "knob_min": kmin, "knob_max": kmax, "knob_jitter_suppressed": suppressed,
             "baseline_buttons": base_btn}
    return events, stats


def decode_command(payload):
    """EP1 command bytes -> (name, description)."""
    if not payload:
        return "empty", ""
    c = payload[0]
    if c == 0x0C:
        vals = list(payload[1:32])
        extra = payload[32:]
        d = "LED frame: " + " ".join("%d" % v for v in vals)
        if len(vals) < 31:
            d += "  (only %d values)" % len(vals)
        if extra.strip(b"\x00"):
            d += "  extra: " + extra.hex(" ")
        return "led", d
    if c == 0x0B:
        return "auto", "auto message: " + payload.hex(" ")
    if c == 0x01:
        return "info", "get device info: " + payload.hex(" ")
    return "cmd%02X" % c, payload.hex(" ")


# ---------------------------------------------------------------------------
# Bursts and alignment with the script
# ---------------------------------------------------------------------------

class Burst(object):
    def __init__(self, events):
        self.events = events
        self.start = events[0].t
        self.end = events[-1].t
        presses = []
        self.press_events = defaultdict(int)
        knob_first, knob_lo, knob_hi = {}, {}, {}
        enc_first, enc_abs = {}, defaultdict(int)
        for e in events:
            if e.kind == "btn" and e.delta > 0:
                if e.idx not in presses:
                    presses.append(e.idx)
                self.press_events[e.idx] += 1
            elif e.kind == "knob":
                knob_first.setdefault(e.idx, e.t)
                knob_lo[e.idx] = min(knob_lo.get(e.idx, e.val), e.val)
                knob_hi[e.idx] = max(knob_hi.get(e.idx, e.val), e.val)
            elif e.kind == "enc":
                enc_first.setdefault(e.idx, e.t)
                enc_abs[e.idx] += abs(e.delta)
        self.press_order = presses
        moved = [w for w in knob_first if knob_hi[w] - knob_lo[w] >= KNOB_MOVE]
        self.knobs_moved = sorted(moved, key=lambda w: knob_first[w])
        turned = [n for n in enc_first if enc_abs[n] >= ENC_MOVE]
        self.encs_moved = sorted(turned, key=lambda n: enc_first[n])

    def describe(self):
        return "%.1f-%.1f s: %d press(es) on %d bit(s), %d knob(s) moved, %d encoder(s) turned" % (
            self.start, self.end, sum(self.press_events.values()), len(self.press_order),
            len(self.knobs_moved), len(self.encs_moved))


def make_bursts(events, gap):
    evs = sorted(events, key=lambda e: e.t)
    bursts, cur = [], []
    for e in evs:
        if cur and e.t - cur[-1].t > gap:
            bursts.append(Burst(cur))
            cur = []
        cur.append(e)
    if cur:
        bursts.append(Burst(cur))
    return bursts


def shape_ok(g, b):
    if g.kind == "buttons":
        return len(b.press_order) == g.nbits
    if g.kind == "knobs":
        return len(b.knobs_moved) == len(g.items) and not b.press_order
    if g.kind == "encoders":
        return len(b.encs_moved) == len(g.items) and not b.press_order
    return False


def align(bursts, groups):
    """Order-preserving matching of groups to bursts; extra bursts may be skipped.

    Ties prefer later bursts so a re-done group replaces the first attempt.
    Returns ([burst index or None per group], matches).
    """
    n, m = len(groups), len(bursts)
    ok = [[shape_ok(groups[i], bursts[j]) for j in range(m)] for i in range(n)]
    best = [[0] * (m + 1) for _ in range(n + 1)]
    for i in range(1, n + 1):
        for j in range(1, m + 1):
            v = max(best[i - 1][j], best[i][j - 1])
            if ok[i - 1][j - 1]:
                v = max(v, best[i - 1][j - 1] + 1)
            best[i][j] = v
    res = [None] * n
    i, j = n, m
    while i > 0 and j > 0:
        if ok[i - 1][j - 1] and best[i][j] == best[i - 1][j - 1] + 1:
            res[i - 1] = j - 1
            i -= 1
            j -= 1
        elif best[i][j] == best[i][j - 1]:
            j -= 1
        else:
            i -= 1
    return res, best[n][m]


def best_alignment(events, gap):
    """Try the requested gap first, then neighbours. Returns (gap, bursts, idx, matches)."""
    tries = [gap] + [g for g in GAP_TRIES if abs(g - gap) > 1e-9]
    best = None
    for g in tries:
        bursts = make_bursts(events, g)
        idx, matches = align(bursts, SCRIPT)
        if best is None or matches > best[3]:
            best = (g, bursts, idx, matches)
        if matches == len(SCRIPT):
            break
    return best


def loc_button(bit):
    return {"kind": "button", "byte": 1 + bit // 8, "bit": bit % 8}


def assign_groups(bursts, idx, base_btn):
    """Fill controls from matched groups. Returns (assigned, notes, checks)."""
    assigned = OrderedDict()
    notes, checks = [], []
    for g, bi in zip(SCRIPT, idx):
        if bi is None:
            notes.append("group %d (%s): no burst matched; controls left unassigned" % (g.gid, g.title))
            continue
        b = bursts[bi]
        if g.gid in CROSS_CHECK_GIDS:
            continue
        if g.kind == "buttons":
            ctrl = []
            for cid, _ in g.items:
                if cid not in ctrl:
                    ctrl.append(cid)
            for cid, bit in zip(ctrl, b.press_order):
                loc = loc_button(bit)
                if base_btn is not None and (base_btn >> bit & 1):
                    loc["active_low"] = True
                assigned[cid] = loc
        elif g.kind == "knobs":
            for (cid, _), w in zip(g.items, b.knobs_moved):
                assigned[cid] = {"kind": "knob", "word": w}
        elif g.kind == "encoders":
            for (cid, _), nib in zip(g.items, b.encs_moved):
                assigned[cid] = {"kind": "encoder", "nibble": nib}
    # cross-checks: group 14 (SHIFT) and 15 (HOTCUE) re-press controls already assigned
    for g in SCRIPT:
        if g.gid not in CROSS_CHECK_GIDS:
            continue
        bi = idx[g.gid - 1]
        if bi is None:
            checks.append("group %d (%s): not found in the capture, so no cross-check" % (g.gid, g.title))
            continue
        want = []
        for cid, _ in g.items:
            loc = assigned.get(cid)
            bit = None if loc is None else (loc["byte"] - 1) * 8 + loc["bit"]
            if bit is not None and bit not in want:
                want.append(bit)
        got = bursts[bi].press_order
        if len(want) == len(g.items) - 1 and got == want:
            checks.append("group %d (%s): OK, the same bits again, in the same order" % (g.gid, g.title))
        else:
            checks.append("group %d (%s): MISMATCH expected bits %s, saw %s. Check this unit's assignments."
                          % (g.gid, g.title, want, got))
    return assigned, notes, checks


def assign_by_order(events, base_btn):
    """Fallback without bursts: first-press order, first-move order."""
    presses, kfirst, klo, khi, efirst, eabs = [], {}, {}, {}, {}, defaultdict(int)
    for e in sorted(events, key=lambda e: e.t):
        if e.kind == "btn" and e.delta > 0 and e.idx not in presses:
            presses.append(e.idx)
        elif e.kind == "knob":
            kfirst.setdefault(e.idx, e.t)
            klo[e.idx] = min(klo.get(e.idx, e.val), e.val)
            khi[e.idx] = max(khi.get(e.idx, e.val), e.val)
        elif e.kind == "enc":
            efirst.setdefault(e.idx, e.t)
            eabs[e.idx] += abs(e.delta)
    knobs = sorted([w for w in kfirst if khi[w] - klo[w] >= KNOB_MOVE], key=lambda w: kfirst[w])
    encs = sorted([n for n in efirst if eabs[n] >= ENC_MOVE], key=lambda n: efirst[n])
    button_ids, knob_ids, enc_ids = [], [], []
    for g in SCRIPT:
        if g.gid in CROSS_CHECK_GIDS:
            continue
        for cid, _ in g.items:
            tgt = {"buttons": button_ids, "knobs": knob_ids, "encoders": enc_ids}[g.kind]
            if cid not in tgt:
                tgt.append(cid)
    assigned = OrderedDict()
    for cid, bit in zip(button_ids, presses):
        loc = loc_button(bit)
        if base_btn is not None and (base_btn >> bit & 1):
            loc["active_low"] = True
        assigned[cid] = loc
    for cid, w in zip(knob_ids, knobs):
        assigned[cid] = {"kind": "knob", "word": w}
    for cid, nib in zip(enc_ids, encs):
        assigned[cid] = {"kind": "encoder", "nibble": nib}
    return assigned


def drop_conflicts(assigned):
    seen = defaultdict(list)
    for cid, loc in assigned.items():
        k = tuple(sorted((a, b) for a, b in loc.items() if a != "active_low"))
        seen[k].append(cid)
    conflicts = [v for v in seen.values() if len(v) > 1]
    for group in conflicts:
        for cid in group:
            del assigned[cid]
    return conflicts


# ---------------------------------------------------------------------------
# LED analysis
# ---------------------------------------------------------------------------

def _frame_at(frames, times, t):
    i = bisect.bisect_right(times, t) - 1
    return frames[i][1] if i >= 0 else None


def _diff(a, b):
    if a is None or b is None:
        return {}
    out = OrderedDict()
    for i in range(min(len(a), len(b))):
        if a[i] != b[i]:
            out[str(i)] = {"name": LED_NAMES[i] if i < len(LED_NAMES) else "?", "from": a[i], "to": b[i]}
    return out


def _windows_from_presses(events, bit, mode):
    ev = sorted([e for e in events if e.kind == "btn" and e.idx == bit], key=lambda e: e.t)
    wins = []
    if mode == "hold":
        start = None
        for e in ev:
            if e.delta > 0 and start is None:
                start = e.t
            elif e.delta < 0 and start is not None:
                wins.append((start, e.t))
                start = None
        if start is not None:
            wins.append((start, start + 10.0))
    else:   # toggle: press 1 turns on, press 2 turns off, ...
        ups = [e.t for e in ev if e.delta > 0]
        for i in range(0, len(ups), 2):
            wins.append((ups[i], ups[i + 1] if i + 1 < len(ups) else ups[i] + 10.0))
    return wins


def analyse_leds(cmds, events, assigned, lag=0.3):
    frames = []
    for t, cmd, _ep, payload in cmds:
        if cmd == "out" and payload and payload[0] == 0x0C:
            vals = list(payload[1:32])
            if not frames or frames[-1][1] != vals:
                frames.append((t, vals))
    times = [f[0] for f in frames]
    user = [e.t for e in events]
    t_user0 = min(user) if user else float("inf")
    res = OrderedDict()
    res["frames_total"] = len(frames)
    startup = [f for f in frames if f[0] < t_user0]
    res["startup"] = {"until": None if t_user0 == float("inf") else round(t_user0, 3),
                      "frames": [{"t": round(t, 3), "values": v} for t, v in startup]}

    def phase(bit_ctrl, mode):
        loc = assigned.get(bit_ctrl)
        out = []
        if not loc or loc["kind"] != "button":
            return out
        bit = (loc["byte"] - 1) * 8 + loc["bit"]
        for t0, t1 in _windows_from_presses(events, bit, mode):
            inside = [f for f in frames if t0 <= f[0] <= t1 + lag]
            before = _frame_at(frames, times, t0 - 1e-6)
            last = _frame_at(frames, times, t1 - 1e-6)     # the state while still held
            out.append(OrderedDict([
                ("window", [round(t0, 3), round(t1, 3)]),
                ("frame_before", before),
                ("frames_inside", [{"t": round(t, 3), "values": v} for t, v in inside]),
                ("frame_while_held", last),
                ("changed", _diff(before, last))]))
        return out

    res["shift"] = phase("shift", "hold")
    res["hotcue"] = phase("hotcue", "toggle")
    return res


# ---------------------------------------------------------------------------
# The whole analysis
# ---------------------------------------------------------------------------

def find_report_ep(packets, key, override=None):
    cands = Counter(p.ep for p in packets
                    if (p.bus, p.dev) == key and p.is_in and p.ttype in (1, 3)
                    and len(p.data) >= REPORT_MIN)
    if override and cands.get(override):
        return override
    if cands.get(REPORT_EP):
        return REPORT_EP
    return cands.most_common(1)[0][0] if cands else None


def analyse(f, gap=DEFAULT_GAP, known=KNOWN_SERIALS, forced=None, report_ep=None, hyst=KNOB_HYST):
    packets, devices, traffic, _t0, nrec = load_capture(f)
    if not nrec:
        raise CaptureError("no USBPcap packets (link type 249) in this file")
    resolve_serials(devices, known)
    forced = forced or {}
    by_dev = defaultdict(list)
    for p in packets:
        by_dev[(p.bus, p.dev)].append(p)
    result = OrderedDict()
    result["packets"] = len(packets)
    result["records"] = nrec
    result["duration"] = max([p.t for p in packets], default=0.0)
    result["traffic"] = traffic
    result["devices"] = devices
    result["warnings"] = []
    units = []
    for key, dev in devices.items():
        pk = by_dev.get(key, [])
        if dev.vid is not None and (dev.vid, dev.pid) != (X1_VID, X1_PID):
            continue
        ep = find_report_ep(pk, key, report_ep)
        if ep is None:
            continue
        reports = [(p.t, p.data) for p in pk if p.is_in and p.ep == ep and p.ttype in (1, 3)
                   and len(p.data) >= REPORT_MIN]
        events, stats = decode_reports(reports, hyst)
        seen = set()
        cmds = []
        for p in pk:
            if p.ttype not in (1, 3) or p.ep != CMD_EP or not p.data:
                continue
            if not p.is_in:
                sig = (p.irp, p.data)
                if sig in seen:
                    continue
                seen.add(sig)
            cmds.append((p.t, "in" if p.is_in else "out", p.ep, p.data))
        u = OrderedDict(key=key, dev=dev, ep=ep, events=events, stats=stats, cmds=cmds, reports=reports)
        units.append(u)
    if not units:
        result["warnings"].append("No X1 found: no device sent 24-byte reports on a bulk/interrupt IN endpoint.")
    # serial naming
    for u in units:
        k = u["key"]
        label = forced.get("%d.%d" % k) or forced.get(str(k[1]))
        if label:
            u["dev"].serial, u["dev"].serial_src = label, "--assign"
    unnamed = [u for u in units if not u["dev"].serial]
    if unnamed:
        free = [s for s in known if s not in [x["dev"].serial for x in units]]
        unnamed.sort(key=lambda u: min([e.t for e in u["events"]] or [1e18]))
        for u, s in zip(unnamed, free):
            u["dev"].serial = s
            u["dev"].serial_src = "INFERRED from the order the units were used"
            result["warnings"].append(
                "Device %d.%d has no serial in the capture; named %s because it was used in that position. "
                "Check that you did KOQMMTS7 first." % (u["key"][0], u["key"][1], s))
    for u in units:
        u["label"] = u["dev"].serial or ("addr%d.%d" % u["key"])
        u["warnings"] = []
        ev = u["events"]
        base = u["stats"]["baseline_buttons"]
        if not ev:
            u["mode"] = "none"
            u["assigned"], u["checks"], u["conflicts"], u["bursts"], u["idx"] = OrderedDict(), [], [], [], []
            u["warnings"].append("No input events decoded for this unit.")
            u["leds"] = analyse_leds(u["cmds"], ev, {})
            continue
        g, bursts, idx, matches = best_alignment(ev, gap)
        u["gap"], u["bursts"], u["idx"], u["matches"] = g, bursts, idx, matches
        if matches == len(SCRIPT):
            u["mode"] = "groups"
            assigned, notes, checks = assign_groups(bursts, idx, base)
        elif matches >= len(SCRIPT) // 2:
            u["mode"] = "groups-partial"
            assigned, notes, checks = assign_groups(bursts, idx, base)
            u["warnings"].append("Only %d of %d groups matched the script; treat missing controls as unknown."
                                 % (matches, len(SCRIPT)))
        else:
            u["mode"] = "order-only"
            assigned, checks = assign_by_order(ev, base), []
            notes = ["The bursts did not line up with the script (%d of %d groups); assigned by first-press "
                     "order only. LOW CONFIDENCE: verify before use." % (matches, len(SCRIPT))]
        u["warnings"].extend(notes)
        u["conflicts"] = drop_conflicts(assigned)
        if u["conflicts"]:
            u["warnings"].append("Two controls got the same location and were dropped: %s" % u["conflicts"])
        if any(c.find("MISMATCH") >= 0 for c in checks):
            u["warnings"].append("A cross-check failed; do not trust this unit's map without review.")
        u["assigned"], u["checks"] = assigned, checks
        u["leds"] = analyse_leds(u["cmds"], ev, assigned)
        u["enc_dir"] = encoder_directions(bursts, idx)
    result["units"] = units
    return result


def encoder_directions(bursts, idx):
    out = OrderedDict()
    for g in SCRIPT:
        if g.kind != "encoders":
            continue
        bi = idx[g.gid - 1]
        if bi is None:
            continue
        b = bursts[bi]
        for (cid, _), nib in zip(g.items, b.encs_moved):
            deltas = [e.delta for e in b.events if e.kind == "enc" and e.idx == nib]
            first = next((d for d in deltas if d), 0)
            out[cid] = {"nibble": nib, "clockwise_counter_step": 1 if first > 0 else -1 if first < 0 else 0,
                        "steps_each_way": sum(abs(d) for d in deltas) // 2,
                        "net": sum(deltas)}
    return out


# ---------------------------------------------------------------------------
# Output
# ---------------------------------------------------------------------------

def fragment(result):
    frag = OrderedDict()
    for u in result["units"]:
        if u["assigned"]:
            frag[u["label"]] = OrderedDict(
                (cid, u["assigned"][cid]) for cid in script_control_ids() if cid in u["assigned"])
    return frag


def fragment_trustworthy(result):
    return bool(result["units"]) and all(
        u["mode"] == "groups" and not u["conflicts"] and not any("MISMATCH" in c for c in u["checks"])
        for u in result["units"])


def led_json(result):
    return OrderedDict((u["label"], u["leds"]) for u in result["units"])


def _timeline(u, lines):
    ev = sorted(u["events"], key=lambda e: e.t)
    i = 0
    while i < len(ev):
        e = ev[i]
        if e.kind == "btn":
            lines.append("%9.3f  btn  bit %2d (byte %d bit %d)  %s" % (
                e.t, e.idx, 1 + e.idx // 8, e.idx % 8, "PRESSED" if e.delta > 0 else "released"))
            i += 1
            continue
        j = i
        while j + 1 < len(ev) and ev[j + 1].kind == e.kind and ev[j + 1].idx == e.idx \
                and ev[j + 1].t - ev[j].t <= 0.6:
            j += 1
        run = ev[i:j + 1]
        if e.kind == "knob":
            lines.append("%9.3f  knob word %d  %4d -> %4d  (%d steps, until %.3f)" % (
                e.t, e.idx, run[0].val - run[0].delta, run[-1].val, len(run), run[-1].t))
        else:
            lines.append("%9.3f  enc  nibble %d  net %+d over %d step(s), counter now %d (until %.3f)" % (
                e.t, e.idx, sum(r.delta for r in run), len(run), run[-1].val, run[-1].t))
        i = j + 1


def render_report(result, source, timeline=False):
    L = []
    w = L.append
    w("X1 capture decode: %s" % source)
    w("=" * 70)
    w("USBPcap records %d, kept %d, duration %.1f s" % (result["records"], result["packets"], result["duration"]))
    for x in result["warnings"]:
        w("WARNING: " + x)
    w("")
    w("Devices seen")
    for key, d in sorted(result["devices"].items()):
        vp = "%04X:%04X" % (d.vid, d.pid) if d.vid is not None else "no device descriptor"
        w("  bus %d addr %d  %s  serial=%s" % (key[0], key[1], vp, d.serial or "-"))
    w("")
    w("Traffic (bus.addr ep dir type: packets, data bytes, min..max size)")
    for (bus, dev, ep, is_in, tt), (cnt, byt, lo, hi) in sorted(result["traffic"].items()):
        w("  %d.%d  ep%d %s %-4s  %7d pkts  %9d B  %s" % (
            bus, dev, ep, "IN " if is_in else "OUT", TRANSFER_NAMES.get(tt, tt), cnt, byt,
            "%d..%d" % (lo, hi) if hi else "-"))
    for u in result["units"]:
        st = u["stats"]
        w("")
        w("-" * 70)
        w("UNIT %s  (bus %d addr %d, serial: %s)" % (u["label"], u["key"][0], u["key"][1],
                                                     u["dev"].serial_src or "unknown"))
        w("-" * 70)
        dur = (u["reports"][-1][0] - u["reports"][0][0]) if u["reports"] else 0
        w("Reports on EP%d: %d over %.1f s (%.0f/s). Flag byte values: %s. Flags %s." % (
            u["ep"], st["reports"], dur, st["reports"] / dur if dur else 0,
            ", ".join("0x%02X x%d" % kv for kv in sorted(st["flags"].items())),
            "honoured" if st["honor_flags"] else "ignored (every report had bits 0-2 clear)"))
        w("Knob jitter changes suppressed (<%d counts): %d" % (KNOB_HYST, st["knob_jitter_suppressed"]))
        w("Assignment mode: %s" % u["mode"])
        if u.get("bursts") is not None and u["bursts"]:
            w("Gap used to split groups: %.1f s; %d bursts found, %d of %d script groups matched" % (
                u.get("gap", 0), len(u["bursts"]), u.get("matches", 0), len(SCRIPT)))
            w("")
            w("Group  matched burst")
            for g, bi in zip(SCRIPT, u["idx"]):
                w("  %2d   %-52s %s" % (g.gid, g.title[:52],
                                       u["bursts"][bi].describe() if bi is not None else "NOT FOUND"))
        for x in u["warnings"]:
            w("WARNING: " + x)
        for c in u["checks"]:
            w("CHECK: " + c)
        w("")
        w("Assignments")
        for cid in script_control_ids():
            loc = u["assigned"].get(cid)
            if loc is None:
                w("  %-28s ??" % cid)
            elif loc["kind"] == "button":
                w("  %-28s button  byte %d bit %d%s" % (cid, loc["byte"], loc["bit"],
                                                       "  (active low)" if loc.get("active_low") else ""))
            elif loc["kind"] == "knob":
                w("  %-28s knob    word %d  (raw %s..%s seen)" % (
                    cid, loc["word"], st["knob_min"][loc["word"]], st["knob_max"][loc["word"]]))
            else:
                w("  %-28s encoder nibble %d" % (cid, loc["nibble"]))
        if u.get("enc_dir"):
            w("")
            w("Encoder direction (counter step on the first, clockwise, move)")
            for cid, d in u["enc_dir"].items():
                w("  %-20s nibble %d  clockwise = counter %s   about %d steps each way, net %+d" % (
                    cid, d["nibble"], "UP" if d["clockwise_counter_step"] > 0 else
                    "DOWN" if d["clockwise_counter_step"] < 0 else "?", d["steps_each_way"], d["net"]))
        w("")
        w("EP1 commands: %d (OUT %d, IN %d)" % (
            len(u["cmds"]), sum(1 for c in u["cmds"] if c[1] == "out"), sum(1 for c in u["cmds"] if c[1] == "in")))
        shown = 0
        for t, d, _ep, payload in u["cmds"]:
            name, text = decode_command(payload)
            if d == "out" and name == "led":
                continue
            w("  %9.3f  %-3s %-5s %s" % (t, d.upper(), name, text))
            shown += 1
            if shown >= 60:
                w("  ... (more in the JSON/timeline)")
                break
        w("")
        led = u["leds"]
        w("LED frames (0x0C): %d distinct changes" % led["frames_total"])
        s = led["startup"]
        w("  startup (before first input, until %s): %d frame(s)" % (s["until"], len(s["frames"])))
        for fr in s["frames"][:6]:
            w("    %9.3f  %s" % (fr["t"], " ".join("%d" % v for v in fr["values"])))
        if len(s["frames"]) > 6:
            w("    ... %d more" % (len(s["frames"]) - 6))
        for name in ("shift", "hotcue"):
            wins = led[name]
            w("  %s: %d window(s)" % (name.upper(), len(wins)))
            for wd in wins:
                w("    window %.3f-%.3f s, %d frame(s) inside" % (wd["window"][0], wd["window"][1],
                                                                    len(wd["frames_inside"])))
                if wd["changed"]:
                    for k, v in wd["changed"].items():
                        w("      LED %2s (%s): %d -> %d" % (k, v["name"], v["from"], v["to"]))
                else:
                    w("      no LED value changed between before and end of window")
    w("")
    if timeline:
        for u in result["units"]:
            w("")
            w("TIMELINE for unit %s" % u["label"])
            _timeline(u, L)
    return "\n".join(L) + "\n"


def timeline_text(result):
    L = []
    for u in result["units"]:
        L.append("TIMELINE for unit %s" % u["label"])
        _timeline(u, L)
        for t, d, _ep, payload in u["cmds"]:
            name, text = decode_command(payload)
            L.append("%9.3f  EP1 %-3s %-5s %s" % (t, d.upper(), name, text))
        L.append("")
    return "\n".join(L)


def main(argv=None):
    ap = argparse.ArgumentParser(description="Decode a USBPcap capture of Traktor driving two Kontrol X1 MK1.")
    ap.add_argument("capture", nargs="?", help="a .pcapng or .pcap file with USBPcap link type 249")
    ap.add_argument("--gap", type=float, default=DEFAULT_GAP, help="seconds of silence that split groups (default 4.0)")
    ap.add_argument("--out-prefix", help="write PREFIX.report.txt, .timeline.txt, .fragment.json, .leds.json "
                                         "(default: next to the capture)")
    ap.add_argument("--assign", action="append", default=[], metavar="BUS.ADDR=SERIAL",
                    help="force a device's serial, e.g. 1.5=KOQMMTS7 (ADDR alone also works)")
    ap.add_argument("--knob-hyst", type=int, default=KNOB_HYST,
                    help="ignore knob changes smaller than this many counts of 4096 (default %d)" % KNOB_HYST)
    ap.add_argument("--report-ep", type=int, help="report endpoint number if it is not 4")
    ap.add_argument("--timeline", action="store_true", help="also print the full change timeline")
    ap.add_argument("--print-script", action="store_true", help="print the action script as Markdown and exit")
    a = ap.parse_args(argv)
    if a.print_script:
        sys.stdout.write(script_markdown())
        return 0
    if not a.capture:
        ap.error("capture file required")
    forced = {}
    for item in a.assign:
        k, _, v = item.partition("=")
        forced[k.strip()] = v.strip().upper()
    try:
        with open(a.capture, "rb") as f:
            result = analyse(f, gap=a.gap, forced=forced, report_ep=a.report_ep,
                             hyst=a.knob_hyst)
    except (CaptureError, OSError) as e:
        sys.stderr.write("error: %s\n" % e)
        return 2
    prefix = a.out_prefix or os.path.splitext(a.capture)[0]
    report = render_report(result, os.path.basename(a.capture), timeline=a.timeline)
    sys.stdout.write(report)
    with open(prefix + ".report.txt", "w", encoding="utf-8") as fh:
        fh.write(render_report(result, os.path.basename(a.capture), timeline=True))
    with open(prefix + ".timeline.txt", "w", encoding="utf-8") as fh:
        fh.write(timeline_text(result))
    frag_name = prefix + (".fragment.json" if fragment_trustworthy(result) else ".fragment.UNVERIFIED.json")
    with open(frag_name, "w", encoding="utf-8") as fh:
        json.dump(fragment(result), fh, indent=2)
    with open(prefix + ".leds.json", "w", encoding="utf-8") as fh:
        json.dump(led_json(result), fh, indent=1)
    sys.stdout.write("\nWrote: %s.report.txt, .timeline.txt, %s, .leds.json\n" % (prefix, os.path.basename(frag_name)))
    return 0 if result["units"] else 1


if __name__ == "__main__":
    sys.exit(main())
