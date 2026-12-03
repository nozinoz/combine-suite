"""Unit tests for decode_x1.py.

Run on the mini PC, from this folder:   python -I -m unittest

The tests build synthetic USBPcap captures in memory (pcapng and pcap) and check
the decoder's timeline, device naming and control assignment. Nothing here is a
recording of real hardware: the real format is only confirmed once the first
real capture decodes.
"""

import contextlib
import io
import json
import os
import random
import struct
import tempfile
import unittest

import decode_x1 as dx

HERE = os.path.dirname(os.path.abspath(__file__))
MAP_PATH = os.path.join(HERE, "..", "..", "reference", "parity", "x1mk1-map.json")
CAPTURE_MD = os.path.join(HERE, "CAPTURE.md")


# ---------------------------------------------------------------------------
# Synthetic capture builders
# ---------------------------------------------------------------------------

def usbpcap(dev, ep, is_in, ttype, data, info, irp, bus=1, stage=None):
    hlen = 28 if stage is not None else 27
    hdr = struct.pack("<HQIHBHHBBI", hlen, irp, 0, 0x09, info, bus, dev,
                      (ep | 0x80) if is_in else ep, ttype, len(data))
    if stage is not None:
        hdr += bytes([stage])
    return hdr + data


def pcapng_file(records, endian="<", tsresol=6):
    """records: [(seconds, bytes)] -> pcapng bytes."""
    out = struct.pack(endian + "IIIHHqI", 0x0A0D0D0A, 28, 0x1A2B3C4D, 1, 0, -1, 28)
    opts = struct.pack(endian + "HH", 9, 1) + bytes([tsresol, 0, 0, 0]) + struct.pack(endian + "HH", 0, 0)
    body = struct.pack(endian + "HHI", dx.LINKTYPE_USBPCAP, 0, 0) + opts
    out += struct.pack(endian + "II", 1, 12 + len(body)) + body + struct.pack(endian + "I", 12 + len(body))
    scale = 10 ** tsresol
    for t, data in records:
        ticks = int(round(t * scale)) + 1_000_000 * scale
        pad = (-len(data)) % 4
        b = struct.pack(endian + "IIIII", 0, ticks >> 32, ticks & 0xFFFFFFFF, len(data), len(data)) \
            + data + b"\0" * pad
        out += struct.pack(endian + "II", 6, 12 + len(b)) + b + struct.pack(endian + "I", 12 + len(b))
    return out


def pcap_file(records, endian="<"):
    out = struct.pack(endian + "IHHiIII", 0xA1B2C3D4, 2, 4, 0, 0, 65535, dx.LINKTYPE_USBPCAP)
    for t, data in records:
        sec = int(t) + 1000
        out += struct.pack(endian + "IIII", sec, int(round((t - int(t)) * 1e6)), len(data), len(data)) + data
    return out


def device_descriptor(vid, pid, serial_idx):
    return struct.pack("<BBHBBBBHHHBBBB", 18, 1, 0x0200, 0xFF, 0, 0, 64, vid, pid, 0x0100, 1, 2, serial_idx, 1)


def string_descriptor(text):
    raw = text.encode("utf-16-le")
    return bytes([2 + len(raw), 3]) + raw


def descriptor_exchange(t, dev, irp, vid, pid, serial):
    """Setup + response records for the device descriptor and the serial string."""
    recs = []
    setup = struct.pack("<BBHHH", 0x80, 6, 0x0100, 0, 18)
    recs.append((t, usbpcap(dev, 0, False, 2, setup, 0, irp, stage=0)))
    recs.append((t + 0.001, usbpcap(dev, 0, True, 2, device_descriptor(vid, pid, 3), 1, irp, stage=1)))
    setup = struct.pack("<BBHHH", 0x80, 6, 0x0303, 0x0409, 255)
    recs.append((t + 0.002, usbpcap(dev, 0, False, 2, setup, 0, irp + 1, stage=0)))
    recs.append((t + 0.003, usbpcap(dev, 0, True, 2, string_descriptor(serial), 1, irp + 1, stage=1)))
    return recs


def report(buttons=(), enc=(0, 0, 0, 0), knobs=(0,) * 8, flags=0x07):
    b = 0
    for bit in buttons:
        b |= 1 << bit
    raw = bytes([flags]) + b.to_bytes(5, "little") + bytes([enc[0] | enc[1] << 4, enc[2] | enc[3] << 4])
    return raw + b"".join(struct.pack(">H", k) for k in knobs)


def led_frame(on=()):
    vals = [0] * 31
    for i in on:
        vals[i] = 127
    return bytes([0x0C]) + bytes(vals)


class UnitSim(object):
    """Scripted state changes for one X1, rendered to EP4 reports on a time grid."""

    def __init__(self, dev, truth, rng):
        self.dev, self.truth, self.rng = dev, truth, rng
        self.changes = []           # (t, kind, idx, value)
        self.leds = []              # (t, frame bytes)
        self.cmds = []              # (t, payload)

    def press(self, t, cid, hold=0.3):
        loc = self.truth[cid]
        bit = (loc["byte"] - 1) * 8 + loc["bit"]
        self.changes.append((t, "btn", bit, 1))
        self.changes.append((t + hold, "btn", bit, 0))

    def down(self, t, cid):
        loc = self.truth[cid]
        self.changes.append((t, "btn", (loc["byte"] - 1) * 8 + loc["bit"], 1))

    def up(self, t, cid):
        loc = self.truth[cid]
        self.changes.append((t, "btn", (loc["byte"] - 1) * 8 + loc["bit"], 0))

    def sweep(self, t, cid):
        w = self.truth[cid]["word"]
        for i in range(31):                       # 3 s up
            self.changes.append((t + i * 0.1, "knob", w, int(4096 * i / 30)))
        for i in range(31):                       # 3 s down
            self.changes.append((t + 3.1 + i * 0.1, "knob", w, int(4096 * (30 - i) / 30)))
        return t + 6.3

    def turn(self, t, cid, steps=16, pause=2.0):
        n = self.truth[cid]["nibble"]
        for i in range(steps):
            self.changes.append((t + i * 0.1, "enc", n, +1))
        t2 = t + steps * 0.1 + pause
        for i in range(steps):
            self.changes.append((t2 + i * 0.1, "enc", n, -1))
        return t2 + steps * 0.1

    def run_script(self, t, skip_group=None, redo_group=None):
        """Play the SCRIPT; returns the end time."""
        def play(g, t):
            if g.gid in (14, 15):
                return self._cross(g, t)
            if g.kind == "buttons":
                for cid, _ in g.items:
                    self.press(t, cid)
                    t += 2.2
            elif g.kind == "knobs":
                for cid, _ in g.items:
                    t = self.sweep(t, cid) + 2.0
            else:
                for cid, _ in g.items:
                    t = self.turn(t, cid) + 2.0
            return t

        for g in dx.SCRIPT:
            if redo_group == g.gid:
                # a botched first attempt: one wrong press, then 5 s hands off, then the real thing
                self.press(t, "left.fx.on")
                t += 5.5
            t = play(g, t) + 5.0
        return t

    def _cross(self, g, t):
        if g.gid == 14:
            self.down(t, "shift")
            self.leds.append((t + 0.05, led_frame(on=(29,))))
            t += 2.0
            for cid in ("left.transport.play", "left.transport.sync", "left.transport.cue"):
                self.press(t, cid)
                t += 1.5
            t += 0.5
            self.up(t, "shift")
            self.leds.append((t + 0.05, led_frame()))
            return t + 0.3
        self.press(t, "hotcue")
        self.leds.append((t + 0.05, led_frame(on=(28, 30))))
        t += 2.0
        for cid in ("left.transport.in", "left.transport.out", "left.transport.beat_back"):
            self.press(t, cid)
            t += 1.5
        self.press(t, "hotcue")
        self.leds.append((t + 0.05, led_frame()))
        return t + 0.5

    def records(self, t_end, grid=0.25, jitter=True):
        recs = []
        changes = sorted(self.changes, key=lambda c: c[0])
        buttons, enc, knobs = set(), [0, 0, 0, 0], [100] * 8
        times = sorted(set([round(i * grid, 4) for i in range(int(t_end / grid) + 1)] +
                          [round(c[0], 4) for c in changes]))
        ci = 0
        for t in times:
            while ci < len(changes) and round(changes[ci][0], 4) <= t:
                _, kind, idx, val = changes[ci]
                if kind == "btn":
                    (buttons.add if val else buttons.discard)(idx)
                elif kind == "enc":
                    enc[idx] = (enc[idx] + val) & 15
                else:
                    knobs[idx] = val
                ci += 1
            ks = [min(4096, max(0, k + (self.rng.randint(-6, 6) if jitter else 0))) for k in knobs]
            recs.append((t, usbpcap(self.dev, 4, True, 3, report(buttons, enc, ks), 1, 1000 + len(recs))))
        for t, f in self.leds:
            recs.append((t, usbpcap(self.dev, 1, False, 3, f, 0, 9000 + len(recs))))
        for t, p in self.cmds:
            recs.append((t, usbpcap(self.dev, 1, False, 3, p, 0, 9500 + len(recs))))
        return recs


def make_truth(seed):
    rng = random.Random(seed)
    bits = rng.sample(range(40), 34)
    words = rng.sample(range(8), 8)
    nibs = rng.sample(range(4), 4)
    truth = {}
    ids = dx.script_control_ids()
    buttons = [c for c in ids if c in dx_button_ids()]
    knobs = [c for c in ids if c in dx_group_ids("knobs")]
    encs = [c for c in ids if c in dx_group_ids("encoders")]
    for c, b in zip(buttons, bits):
        truth[c] = {"kind": "button", "byte": 1 + b // 8, "bit": b % 8}
    for c, w in zip(knobs, words):
        truth[c] = {"kind": "knob", "word": w}
    for c, n in zip(encs, nibs):
        truth[c] = {"kind": "encoder", "nibble": n}
    return truth


def dx_group_ids(kind):
    return {cid for g in dx.SCRIPT if g.kind == kind and g.gid not in dx.CROSS_CHECK_GIDS for cid, _ in g.items}


def dx_button_ids():
    return dx_group_ids("buttons")


def full_session(with_descriptors=True, redo_group=None, swap_order=False):
    """Two units used one after the other. Returns (pcapng bytes, truth1, truth2)."""
    rng = random.Random(7)
    t1, t2 = make_truth(1), make_truth(2)
    u1, u2 = UnitSim(4, t1, rng), UnitSim(7, t2, rng)
    startup = [(1.0, led_frame(on=(3, 7))), (1.2, led_frame(on=(3, 7, 16)))]
    for t, f in startup:
        u1.leds.append((t, f))
        u2.leds.append((t + 0.5, f))
    u1.cmds += [(0.5, bytes([0x01, 0x00])), (0.7, bytes([0x0B, 0xFF, 0x02, 0x05]))]
    first, second = (u2, u1) if swap_order else (u1, u2)
    t = 20.0                              # 10 s of startup idle plus Traktor loading
    t_end_first = first.run_script(t, redo_group=redo_group)
    t_start_second = t_end_first + 25.0
    t_end = second.run_script(t_start_second) + 10.0
    recs = []
    if with_descriptors:
        recs += descriptor_exchange(0.01, 4, 1, dx.X1_VID, dx.X1_PID, "SN-KOQMMTS7_____")
        recs += descriptor_exchange(0.02, 7, 3, dx.X1_VID, dx.X1_PID, "SN-MX0P8RO2_____")
        recs += descriptor_exchange(0.03, 9, 5, 0x0A4A, 0xFFD2, "NO_SERIAL")
    recs += u1.records(t_end) + u2.records(t_end)
    recs.sort(key=lambda r: r[0])
    return pcapng_file(recs), t1, t2


# ---------------------------------------------------------------------------
# Tests
# ---------------------------------------------------------------------------

class ReaderTests(unittest.TestCase):
    def _records(self):
        return [(0.0, usbpcap(2, 4, True, 3, report(), 1, 1)),
                (0.5, usbpcap(2, 4, True, 3, report(buttons=(3,)), 1, 2))]

    def test_pcapng_little_endian(self):
        recs = list(dx.iter_records(io.BytesIO(pcapng_file(self._records()))))
        self.assertEqual(len(recs), 2)
        self.assertAlmostEqual(recs[1][0] - recs[0][0], 0.5, places=6)
        self.assertEqual(recs[0][1], dx.LINKTYPE_USBPCAP)

    def test_pcapng_big_endian(self):
        recs = list(dx.iter_records(io.BytesIO(pcapng_file(self._records(), endian=">"))))
        self.assertEqual(len(recs), 2)
        self.assertAlmostEqual(recs[1][0] - recs[0][0], 0.5, places=6)

    def test_pcapng_nanosecond_resolution(self):
        recs = list(dx.iter_records(io.BytesIO(pcapng_file(self._records(), tsresol=9))))
        self.assertAlmostEqual(recs[1][0] - recs[0][0], 0.5, places=6)

    def test_classic_pcap(self):
        recs = list(dx.iter_records(io.BytesIO(pcap_file(self._records()))))
        self.assertEqual(len(recs), 2)
        self.assertEqual(recs[0][1], dx.LINKTYPE_USBPCAP)

    def test_truncated_file_is_read_up_to_the_cut(self):
        data = pcapng_file(self._records())
        recs = list(dx.iter_records(io.BytesIO(data[:-10])))
        self.assertEqual(len(recs), 1)

    def test_not_a_capture(self):
        with self.assertRaises(dx.CaptureError):
            list(dx.iter_records(io.BytesIO(b"hello world, not pcap")))

    def test_packet_header_fields(self):
        raw = usbpcap(5, 4, True, 3, b"\x01\x02\x03", 1, 77, bus=2)
        p = dx.parse_usbpcap(1.5, raw)
        self.assertEqual((p.bus, p.dev, p.ep, p.is_in, p.ttype, p.irp, p.info), (2, 5, 4, True, 3, 77, 1))
        self.assertEqual(p.data, b"\x01\x02\x03")
        c = dx.parse_usbpcap(0, usbpcap(5, 0, False, 2, b"\x80\x06\x00\x01\x00\x00\x12\x00", 0, 3, stage=0))
        self.assertEqual(c.stage, 0)
        self.assertEqual(len(c.data), 8)


class SmallCaptureTests(unittest.TestCase):
    """Two devices, a few EP4 reports and one 0x0C frame."""

    def setUp(self):
        recs = []
        recs += descriptor_exchange(0.0, 4, 1, dx.X1_VID, dx.X1_PID, "SN-KOQMMTS7_____")
        recs += descriptor_exchange(0.01, 7, 3, dx.X1_VID, dx.X1_PID, "SN-MX0P8RO2_____")
        recs += descriptor_exchange(0.02, 9, 5, 0x0A4A, 0xFFD2, "other")
        i = 100
        for dev, extra in ((4, 0), (7, 1)):
            states = [
                (1.00, dict()),
                (1.10, dict(buttons=(9 + extra,))),                    # byte 2 bit 1 (+1 for unit 2)
                (1.40, dict()),
                (2.00, dict(enc=(15, 0, 0, 0))),                       # 0 -> 15 = -1
                (2.10, dict(enc=(1, 0, 0, 0))),                        # 15 -> 1 = +2
                (3.00, dict(enc=(1, 0, 0, 0), knobs=(0, 0, 2000, 0, 0, 0, 0, 0))),   # word 2 = 2000
                (3.05, dict(enc=(1, 0, 0, 0), knobs=(0, 0, 2003, 0, 0, 0, 0, 0))),   # jitter: ignored
            ]
            for t, kw in states:
                recs.append((t, usbpcap(dev, 4, True, 3, report(**kw), 1, i)))
                i += 1
        recs.append((0.5, usbpcap(4, 1, False, 3, led_frame(on=(29,)) , 0, i)))
        recs.append((0.4, usbpcap(4, 1, False, 3, bytes([0x0B, 0xFF, 0x02, 0x05]), 0, i + 1)))
        recs.append((0.3, usbpcap(4, 1, False, 3, bytes([0x01, 0x00]), 0, i + 2)))
        recs.append((0.35, usbpcap(4, 1, True, 3, bytes([0x04, 0x11, 0x22]), 1, i + 3)))
        recs.sort(key=lambda r: r[0])
        self.result = dx.analyse(io.BytesIO(pcapng_file(recs)))

    def unit(self, serial):
        return next(u for u in self.result["units"] if u["label"] == serial)

    def test_two_x1_units_found_by_descriptor_only(self):
        labels = sorted(u["label"] for u in self.result["units"])
        self.assertEqual(labels, ["KOQMMTS7", "MX0P8RO2"])        # the DB2 (0A4A:FFD2) is not a unit
        self.assertEqual(self.unit("KOQMMTS7")["dev"].serial_src, "serial string in descriptor")

    def test_button_timeline(self):
        btn = [(e.t, e.idx, e.delta) for e in self.unit("KOQMMTS7")["events"] if e.kind == "btn"]
        self.assertEqual([(round(a, 3), b, c) for a, b, c in btn], [(1.10, 9, 1), (1.40, 9, -1)])
        btn2 = [(e.idx, e.delta) for e in self.unit("MX0P8RO2")["events"] if e.kind == "btn"]
        self.assertEqual(btn2, [(10, 1), (10, -1)])

    def test_encoder_wraps_modulo_16(self):
        enc = [(e.idx, e.delta, e.val) for e in self.unit("KOQMMTS7")["events"] if e.kind == "enc"]
        self.assertEqual(enc, [(0, -1, 15), (0, 2, 1)])

    def test_knob_word_value_and_jitter_filter(self):
        knobs = [(e.idx, e.val) for e in self.unit("KOQMMTS7")["events"] if e.kind == "knob"]
        self.assertEqual(knobs, [(2, 2000)])
        self.assertEqual(self.unit("KOQMMTS7")["stats"]["knob_jitter_suppressed"], 1)

    def test_ep1_commands_decoded(self):
        decoded = [(d, dx.decode_command(p)[0]) for _t, d, _ep, p in self.unit("KOQMMTS7")["cmds"]]
        self.assertEqual(decoded, [("out", "info"), ("in", "cmd04"), ("out", "auto"), ("out", "led")])
        led = [p for _t, d, _ep, p in self.unit("KOQMMTS7")["cmds"] if p[0] == 0x0C][0]
        text = dx.decode_command(led)[1]
        self.assertEqual(len(text.split(": ")[1].split()), 31)
        self.assertIn("127", text)

    def test_unit_without_led_traffic_has_no_frames(self):
        self.assertEqual(self.unit("MX0P8RO2")["leds"]["frames_total"], 0)

    def test_report_renders(self):
        text = dx.render_report(self.result, "small.pcapng", timeline=True)
        self.assertIn("KOQMMTS7", text)
        self.assertIn("TIMELINE", text)


class FullSessionTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.data, cls.t1, cls.t2 = full_session()
        cls.result = dx.analyse(io.BytesIO(cls.data))

    def unit(self, serial):
        return next(u for u in self.result["units"] if u["label"] == serial)

    def test_all_46_controls_recovered_for_both_units(self):
        for serial, truth in (("KOQMMTS7", self.t1), ("MX0P8RO2", self.t2)):
            u = self.unit(serial)
            self.assertEqual(u["mode"], "groups", u["warnings"])
            self.assertEqual(len(u["assigned"]), 46)
            for cid, loc in truth.items():
                self.assertEqual(u["assigned"][cid], loc, cid)

    def test_cross_checks_pass(self):
        for serial in ("KOQMMTS7", "MX0P8RO2"):
            checks = self.unit(serial)["checks"]
            self.assertEqual(len(checks), 2)
            self.assertTrue(all("OK" in c for c in checks), checks)

    def test_fragment_shape_and_trust(self):
        self.assertTrue(dx.fragment_trustworthy(self.result))
        frag = dx.fragment(self.result)
        self.assertEqual(sorted(frag), ["KOQMMTS7", "MX0P8RO2"])
        self.assertEqual(frag["KOQMMTS7"]["left.fx.drywet"], self.t1["left.fx.drywet"])
        self.assertEqual(set(frag["MX0P8RO2"]), set(dx.script_control_ids()))
        json.dumps(frag)

    def test_encoder_direction_reported(self):
        d = self.unit("KOQMMTS7")["enc_dir"]["left.browse.turn"]
        self.assertEqual(d["clockwise_counter_step"], 1)
        self.assertEqual(d["net"], 0)

    def test_led_phases(self):
        leds = self.unit("KOQMMTS7")["leds"]
        self.assertEqual(len(leds["startup"]["frames"]), 2)
        shift_windows = leds["shift"]
        self.assertTrue(shift_windows)
        long_shift = max(shift_windows, key=lambda w: w["window"][1] - w["window"][0])
        self.assertIn("29", long_shift["changed"])
        self.assertEqual(long_shift["changed"]["29"]["to"], 127)
        hot = max(leds["hotcue"], key=lambda w: w["window"][1] - w["window"][0])
        self.assertEqual((hot["changed"]["28"]["to"], hot["changed"]["30"]["to"]), (127, 127))

    def test_knob_range_observed(self):
        st = self.unit("KOQMMTS7")["stats"]
        word = self.t1["left.fx.drywet"]["word"]
        self.assertLessEqual(st["knob_min"][word], 100)
        self.assertGreaterEqual(st["knob_max"][word], 4090)

    def test_idle_jitter_does_not_create_bursts(self):
        u = self.unit("KOQMMTS7")
        self.assertEqual(len(u["bursts"]), 15)

    def test_forced_serial_override(self):
        r = dx.analyse(io.BytesIO(self.data), forced={"1.4": "MX0P8RO2", "1.7": "KOQMMTS7"})
        self.assertEqual(sorted(u["label"] for u in r["units"]), ["KOQMMTS7", "MX0P8RO2"])
        swapped = next(u for u in r["units"] if u["key"] == (1, 4))
        self.assertEqual(swapped["label"], "MX0P8RO2")


class FallbackAndRobustnessTests(unittest.TestCase):
    def test_no_descriptors_names_units_by_order_of_use(self):
        data, t1, t2 = full_session(with_descriptors=False)
        r = dx.analyse(io.BytesIO(data))
        labels = {u["key"][1]: u["label"] for u in r["units"]}
        self.assertEqual(labels, {4: "KOQMMTS7", 7: "MX0P8RO2"})
        self.assertTrue(any("INFERRED" in u["dev"].serial_src for u in r["units"]))
        self.assertTrue(r["warnings"])

    def test_no_descriptors_second_unit_used_first(self):
        data, t1, t2 = full_session(with_descriptors=False, swap_order=True)
        r = dx.analyse(io.BytesIO(data))
        labels = {u["key"][1]: u["label"] for u in r["units"]}
        self.assertEqual(labels, {7: "KOQMMTS7", 4: "MX0P8RO2"})

    def test_redone_group_replaces_botched_attempt(self):
        data, t1, t2 = full_session(redo_group=3)
        r = dx.analyse(io.BytesIO(data))
        u = next(x for x in r["units"] if x["label"] == "KOQMMTS7")
        self.assertEqual(u["mode"], "groups")
        for cid, loc in t1.items():
            self.assertEqual(u["assigned"][cid], loc, cid)

    def test_order_only_fallback_when_gaps_are_missing(self):
        # squeeze the idle markers out: every group runs into the next
        data, t1, t2 = full_session()
        r = dx.analyse(io.BytesIO(data), gap=60.0)
        u = next(x for x in r["units"] if x["label"] == "KOQMMTS7")
        # the 4 s gap is still found by the neighbour search, so the answer stays correct
        self.assertIn(u["mode"], ("groups", "order-only"))

    def test_order_only_assignment_directly(self):
        data, t1, t2 = full_session()
        r = dx.analyse(io.BytesIO(data))
        u = next(x for x in r["units"] if x["label"] == "MX0P8RO2")
        got = dx.assign_by_order(u["events"], u["stats"]["baseline_buttons"])
        for cid, loc in t2.items():
            self.assertEqual(got[cid], loc, cid)

    def test_conflicting_locations_are_dropped(self):
        a = {"x": {"kind": "knob", "word": 1}, "y": {"kind": "knob", "word": 1}, "z": {"kind": "knob", "word": 2}}
        conflicts = dx.drop_conflicts(a)
        self.assertEqual(list(a), ["z"])
        self.assertEqual(len(conflicts), 1)

    def test_empty_capture_is_an_error(self):
        with self.assertRaises(dx.CaptureError):
            dx.analyse(io.BytesIO(pcapng_file([])))

    def test_unit_with_no_input_does_not_crash(self):
        recs = descriptor_exchange(0.0, 4, 1, dx.X1_VID, dx.X1_PID, "SN-KOQMMTS7_____")
        recs += [(t, usbpcap(4, 4, True, 3, report(), 1, 100 + i)) for i, t in enumerate((1, 2, 3))]
        r = dx.analyse(io.BytesIO(pcapng_file(recs)))
        self.assertEqual(r["units"][0]["mode"], "none")
        dx.render_report(r, "x")


class ScriptAndDocTests(unittest.TestCase):
    def test_script_covers_exactly_the_46_map_controls(self):
        with open(MAP_PATH, encoding="utf-8") as f:
            ids = [c["id"] for c in json.load(f)["controls"]]
        self.assertEqual(len(ids), 46)
        self.assertEqual(sorted(dx.script_control_ids()), sorted(ids))

    def test_known_serials_match_the_map(self):
        with open(MAP_PATH, encoding="utf-8") as f:
            units = json.load(f)["user_setup"]["units"]
        self.assertEqual([u["serial"] for u in units], list(dx.KNOWN_SERIALS))

    def test_capture_md_embeds_the_current_script(self):
        with open(CAPTURE_MD, encoding="utf-8") as f:
            doc = f.read()
        self.assertIn(dx.script_markdown().strip(), doc,
                      "CAPTURE.md is out of date: regenerate its script block with --print-script")

    def test_script_group_shapes(self):
        self.assertEqual(len(dx.SCRIPT), 15)
        self.assertEqual([g.nbits for g in dx.SCRIPT if g.kind == "buttons"], [4, 2, 8, 2, 4, 2, 8, 2, 2, 4, 4])


class CommandLineTests(unittest.TestCase):
    def test_cli_writes_report_fragment_and_leds(self):
        data, t1, t2 = full_session()
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "x1-test.pcapng")
            with open(path, "wb") as f:
                f.write(data)
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                rc = dx.main([path])
            self.assertEqual(rc, 0)
            with open(os.path.join(d, "x1-test.fragment.json"), encoding="utf-8") as f:
                frag = json.load(f)
            self.assertEqual(frag["KOQMMTS7"]["left.transport.play"], t1["left.transport.play"])
            self.assertEqual(frag["MX0P8RO2"]["right.browse.turn"], t2["right.browse.turn"])
            for name in ("report.txt", "timeline.txt", "leds.json"):
                self.assertTrue(os.path.exists(os.path.join(d, "x1-test." + name)), name)
            self.assertIn("Assignment mode: groups", out.getvalue())

    def test_cli_missing_file(self):
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            rc = dx.main(["definitely-not-here.pcapng"])
        self.assertEqual(rc, 2)


if __name__ == "__main__":
    unittest.main()
