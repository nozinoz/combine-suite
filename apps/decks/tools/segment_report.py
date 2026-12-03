"""HV-032, the test window of 8 Nov: a one-page summary per soak segment, and A against B.

    python tools/segment_report.py <run folder>
    python tools/segment_report.py <run folder> --trace [--top 30]     (on the laptop)

<run folder> is runs\\soak-gig-<date> from soak-unattended.ps1 -Segments: one folder per segment
(A1, B1, A2, B2), each with health.jsonl, stats.csv and the traces. A folder with health.jsonl
of its own (a run without segments) is read as one segment.

From the health log alone, per segment:
- dropouts (intervals over 2 periods) and intervals over 1.5 periods;
- every slow_callback and callback_gap line, with the thread's own run time against the wall time
  (v0.4.6) and its priority;
- the callback_wobble lines (v0.4.7, at most one a second), sorted by what the log can tell:
    own work       the callback before took long and its thread ran about as long;
    held in it     the callback before took long but its thread ran much less;
    late wake      the callback before was short: the next one came late from the driver;
- the first-callback times (HV-042).

With --trace (needs xperf, so on the laptop), the longest --top wobbles and every slow/gap line
are looked up in the segment's kernel trace (kernel.etl, and kernel-glitch-N.etl) and sorted into
the cases of the HV-032 reading table:
    1  the thread ran through it: its own work, or a hold the OS cannot see
    2  interrupt/DPC work on its processor (the driver named)
    3  it waited (switched out Waiting; the wait reason named)
    4  it was ready but not run (preempted, or readied with no processor; the thread that ran named)
    D  readied late, with no DPC/interrupt to show for it (the driver or the bus was late)
A trace window costs about 30 s of xperf, so --top 30 takes about 15 min a segment.

Writes summary.txt in each segment folder and in the run folder (the comparison).
"""

import json
import re
import subprocess
import sys
from collections import Counter, defaultdict
from datetime import datetime, timezone
from pathlib import Path

NUM = r"(-?[\d.]+)"
RAN = r"([\d.]+) (ms|million cycles)"
WOBBLE = re.compile(
    r"(\d+) intervals? over 1\.5 periods; the longest ([\d.]+) ms, before callback (\d+): the callback before took ([\d.]+) ms "
    r"\(ran " + RAN + r" of it\) and ended on processor (\d+); the thread ran " + RAN + r" in the gap, at priority (-?\d+) "
    r"\(level (-?\d+)\); this one started on processor (\d+) and took ([\d.]+) ms; ended at QPC (\d+) \((\d+) Hz\)"
)
SLOW = re.compile(
    r"the slowest ([\d.]+) ms, callback (\d+), on processor (\d+) at its start and (\d+) at its end; the thread ran " + RAN +
    r" of it, at priority (-?\d+) \(level (-?\d+)\)(?:; ended at QPC (\d+) \((\d+) Hz\))?"
)
GAP = re.compile(
    r"the longest gap ([\d.]+) ms, before callback (\d+) \(the one before ended on processor (\d+), this one started on (\d+)\)"
    r"(?:; the thread ran " + RAN + r" in the gap, at priority (-?\d+) \(level (-?\d+)\))?(?:; ended at QPC (\d+) \((\d+) Hz\))?"
)
CLOCK = re.compile(r"QPC (\d+) at (\d+) Hz is system time (\d+)")
THREAD = re.compile(r": thread (\d+);")
FIRST = re.compile(r"(\d+) ms after the open began")

# the share of the wall time the thread must have run to count as "ran through it"
RAN_SHARE = 0.8


def ms_of(value, unit, mhz):
    """A "ran" figure in ms (the log gives raw cycles when the clock was not known)."""
    v = float(value)
    if unit == "ms":
        return v
    return v * 1e6 / (mhz * 1e3) if mhz else None


def read_health(path):
    seg = {"status": [], "wobbles": [], "slow": [], "gaps": [], "first": [], "threads": [], "clock": None, "events": Counter(), "cpus": None, "version": None}
    for line in open(path, encoding="utf-8", errors="replace"):
        try:
            r = json.loads(line)
        except ValueError:
            continue
        if "uptime_s" in r:
            seg["status"].append(r)
            continue
        kind, detail, t = r.get("event", ""), r.get("detail", ""), r.get("t", "")
        seg["events"][kind] += 1
        if kind == "start":
            m = re.search(r"v(\d+\.\d+\.\d+)", detail)
            seg["version"] = m.group(1) if m else None
        elif kind == "audio_cpus":
            seg["cpus"] = detail
        elif kind == "clock" and (m := CLOCK.search(detail)):
            seg["clock"] = tuple(int(x) for x in m.groups())
        elif kind == "callback_thread" and (m := THREAD.search(detail)):
            seg["threads"].append(int(m.group(1)))
        elif kind == "first_callback" and (m := FIRST.search(detail)):
            seg["first"].append((t, int(m.group(1))))
        elif kind == "callback_wobble" and (m := WOBBLE.search(detail)):
            g = m.groups()
            seg["wobbles"].append({
                "t": t, "count": int(g[0]), "interval": float(g[1]), "callback": int(g[2]), "prev_took": float(g[3]),
                "prev_ran": (g[4], g[5]), "prev_cpu": int(g[6]), "gap_ran": (g[7], g[8]), "prio": int(g[9]), "level": int(g[10]),
                "cpu": int(g[11]), "took": float(g[12]), "qpc": int(g[13]), "hz": int(g[14]),
            })
        elif kind == "slow_callback" and (m := SLOW.search(detail)):
            g = m.groups()
            seg["slow"].append({
                "t": t, "wall": float(g[0]), "callback": int(g[1]), "cpu0": int(g[2]), "cpu1": int(g[3]), "ran": (g[4], g[5]),
                "prio": int(g[6]), "level": int(g[7]), "qpc": int(g[8]) if g[8] else None, "hz": int(g[9]) if g[9] else None,
            })
        elif kind == "callback_gap" and (m := GAP.search(detail)):
            g = m.groups()
            seg["gaps"].append({
                "t": t, "wall": float(g[0]), "callback": int(g[1]), "cpu0": int(g[2]), "cpu1": int(g[3]),
                "ran": (g[4], g[5]) if g[4] else None, "prio": int(g[6]) if g[6] else None,
                "qpc": int(g[8]) if g[8] else None, "hz": int(g[9]) if g[9] else None,
            })
    return seg


def cpu_mhz(seg):
    """The rated clock for raw cycle counts: v0.4.6 logs ms whenever it knew the clock, so 0 (a
    raw count stays unconverted)."""
    return 0


def wobble_class(w, mhz):
    """What the log alone tells of a wobble (see the module doc)."""
    period = 10.667
    if w["prev_took"] >= 0.5 * period:
        ran = ms_of(*w["prev_ran"], mhz)
        if ran is not None and ran >= RAN_SHARE * w["prev_took"]:
            return "own work"
        return "held in it"
    return "late wake"


def slow_class(s, mhz):
    ran = ms_of(*s["ran"], mhz)
    if ran is None:
        return "unknown"
    return "ran through it (case 1)" if ran >= RAN_SHARE * s["wall"] else "not running (cases 2-4: see the trace)"


def summarise(name, seg, trace_cases=None):
    st = seg["status"][-1] if seg["status"] else {}
    first_st = seg["status"][0] if seg["status"] else {}
    minutes = (st.get("uptime_s", 0) - first_st.get("uptime_s", 0)) / 60 if st else 0
    mhz = cpu_mhz(seg)
    lines = [f"Segment {name}: Harvesta v{seg['version'] or '?'}, {minutes:.0f} min of status lines"]
    if seg["cpus"]:
        lines.append(f"  {seg['cpus']}")
    lines.append(f"  callbacks {st.get('callbacks', 0)}; dropouts (over 2 periods) {st.get('gaps', 0)}; over 1.5 periods {st.get('gaps_15', 0)}; "
                 f"slow over 20 ms {st.get('slow_20', 0)}; stalls {st.get('stalls', 0)}; stream errors {st.get('stream_errors', 0)}")
    if minutes:
        lines.append(f"  per hour: dropouts {st.get('gaps', 0) / minutes * 60:.1f}, over 1.5 periods {st.get('gaps_15', 0) / minutes * 60:.0f}")
    if seg["first"]:
        lines.append("  first callbacks: " + ", ".join(f"{ms} ms ({t[11:19]})" for t, ms in seg["first"]))
    if seg["threads"]:
        lines.append(f"  callback threads: {', '.join(str(t) for t in seg['threads'])}")
    for s in seg["slow"]:
        lines.append(f"  slow callback {s['t'][11:19]}: {s['wall']:.1f} ms on CPU {s['cpu0']}->{s['cpu1']}, ran {s['ran'][0]} {s['ran'][1]}, priority {s['prio']} (level {s['level']}): {slow_class(s, mhz)}")
    for g in seg["gaps"]:
        ran = f", ran {g['ran'][0]} {g['ran'][1]} in the gap, priority {g['prio']}" if g["ran"] else ""
        lines.append(f"  callback gap {g['t'][11:19]}: {g['wall']:.1f} ms, CPU {g['cpu0']}->{g['cpu1']}{ran}")
    if seg["wobbles"]:
        c = Counter(wobble_class(w, mhz) for w in seg["wobbles"])
        cpus = Counter(w["cpu"] for w in seg["wobbles"])
        longest = sorted(seg["wobbles"], key=lambda w: -w["interval"])[:5]
        lines.append(f"  wobble lines {len(seg['wobbles'])} (the longest per second): " + ", ".join(f"{k} {v}" for k, v in c.most_common()))
        lines.append("  wobbles by the processor the late callback started on: " + ", ".join(f"CPU {k}: {v}" for k, v in sorted(cpus.items())))
        lines.append("  longest: " + "; ".join(f"{w['interval']:.1f} ms at {w['t'][11:19]} ({wobble_class(w, mhz)})" for w in longest))
    if trace_cases is not None:
        c = Counter(x["case"] for x in trace_cases)
        lines.append(f"  from the kernel trace ({len(trace_cases)} looked up): " + ", ".join(f"case {k} {v}" for k, v in sorted(c.items())))
        named = Counter(x["who"] for x in trace_cases if x.get("who"))
        if named:
            lines.append("  named: " + ", ".join(f"{k} {v}" for k, v in named.most_common(8)))
    return lines, {
        "name": name, "minutes": minutes, "dropouts": st.get("gaps", 0), "over15": st.get("gaps_15", 0),
        "wobble_classes": dict(Counter(wobble_class(w, mhz) for w in seg["wobbles"])),
        "trace_cases": dict(Counter(x["case"] for x in trace_cases)) if trace_cases is not None else None,
        "env": None,
    }


# --- the kernel trace (on the laptop) --------------------------------------------------------

def xperf():
    return str(Path(r"C:\Program Files (x86)\Windows Kits\10\Windows Performance Toolkit\xperf.exe"))


def trace_start_filetime(etl):
    """The trace's start (FILETIME), from xperf's tracestats: the zero of the dump's TimeStamps."""
    out = subprocess.run([xperf(), "-i", str(etl), "-a", "tracestats"], capture_output=True, text=True, errors="replace").stdout
    m = re.search(r"Start time \(UTC\)\s*:\s*(\d+)/(\d+)/(\d+):(\d+):(\d+):(\d+)\.(\d+)", out)
    if not m:
        return None
    y, mo, d, h, mi, s, frac = m.groups()
    dt = datetime(int(y), int(mo), int(d), int(h), int(mi), int(s), tzinfo=timezone.utc)
    base = datetime(1601, 1, 1, tzinfo=timezone.utc)
    return int((dt - base).total_seconds()) * 10_000_000 + int(frac.ljust(7, "0")[:7])


def dump(etl, start_us, end_us, out):
    subprocess.run([xperf(), "-i", str(etl), "-o", str(out), "-a", "dumper", "-range", str(int(start_us)), str(int(end_us))], capture_output=True)
    return out


def parse_dump(path):
    """{event name: [dict of column -> value]} from an xperf dumper CSV (its header lines give the
    columns of each event)."""
    cols, rows = {}, defaultdict(list)
    for line in open(path, encoding="utf-8", errors="replace"):
        parts = [p.strip() for p in line.rstrip("\n").split(",")]
        if len(parts) < 2 or not parts[0]:
            continue
        name = parts[0]
        if parts[1] == "TimeStamp" and name not in rows:
            cols[name] = parts
            continue
        if name in cols:
            rows[name].append(dict(zip(cols[name], parts)))
    return rows


def col(row, *names):
    """A row's value by the first column whose name contains one of `names`."""
    for n in names:
        for k, v in row.items():
            if n.lower() in k.lower():
                return v
    return None


def num(v, default=0.0):
    try:
        return float(v)
    except (TypeError, ValueError):
        return default


def classify(kind, ev, rows, tid, window, period_us=10_667):
    """One slow callback or wobble/gap against the dump of its window (times in trace us)."""
    cs = rows.get("CSwitch", [])
    ready = rows.get("ReadyThread", [])
    dpcs = [r for k in ("DPC", "DPCTmr", "ThreadDPC", "Interrupt") for r in rows.get(k, [])]
    a, b = window

    def busy_on(cpu, lo, hi):
        tot, who = 0.0, Counter()
        for r in dpcs:
            if int(num(col(r, "CPU"), -1)) != cpu:
                continue
            t0, el = num(col(r, "TimeStamp")), num(col(r, "ElapsedTime"))
            overlap = max(0.0, min(hi, t0 + el) - max(lo, t0))
            if overlap > 0:
                tot += overlap
                who[(col(r, "Image!Function") or "?").split("!")[0]] += overlap
        return tot, who

    mine_out = [r for r in cs if int(num(col(r, "Old TID"), -1)) == tid and a <= num(col(r, "TimeStamp")) <= b]
    mine_in = [r for r in cs if int(num(col(r, "New TID"), -1)) == tid and a <= num(col(r, "TimeStamp")) <= b]
    if kind == "slow":
        for r in mine_out:
            state = (col(r, "OldState", "Old State") or "").lower()
            if "wait" in state:
                return {"case": "3", "who": col(r, "Wait Reason") or "waiting"}
            if "ready" in state or "preempt" in state or "standby" in state:
                return {"case": "4", "who": col(r, "New Process") or "?"}
        cpu = ev["cpu0"]
        tot, who = busy_on(cpu, a, b)
        ran = ev.get("ran_ms")
        if ran is not None and tot >= 0.5 * max(0.0, ev["wall"] * 1000 - ran * 1000):
            return {"case": "2", "who": who.most_common(1)[0][0] if who else None}
        return {"case": "1", "who": None}
    # a wobble or gap: when was the thread readied, and when did it run?
    t_in = min((num(col(r, "TimeStamp")) for r in mine_in), default=None)
    rdy = [num(col(r, "TimeStamp")) for r in ready if int(num(col(r, "Rdy TID", "ReadyThread TID", "TID"), -1)) == tid and a <= num(col(r, "TimeStamp")) <= b]
    if t_in is None:
        return {"case": "?", "who": "the thread is not in the window (clock offset?)"}
    t_rdy = max((t for t in rdy if t <= t_in), default=None)
    if t_rdy is not None and t_in - t_rdy > 2000:
        cpu_in = int(num(col(min(mine_in, key=lambda r: num(col(r, "TimeStamp"))), "CPU"), -1))
        ran = [r for r in cs if int(num(col(r, "CPU"), -1)) == cpu_in and t_rdy <= num(col(r, "TimeStamp")) <= t_in]
        who = Counter(col(r, "New Process") or "?" for r in ran)
        return {"case": "4", "who": who.most_common(1)[0][0] if who else None}
    expected = a + period_us
    if t_rdy is not None and t_rdy - expected > 2000:
        who = Counter()
        for cpu in range(64):
            who.update(busy_on(cpu, expected, t_rdy)[1])
        if who:
            return {"case": "2", "who": who.most_common(1)[0][0]}
        return {"case": "D", "who": None}
    return {"case": "1", "who": None}


def trace_cases(folder, seg, top):
    etl = folder / "kernel.etl"
    if not etl.exists() or not seg["clock"] or not seg["threads"]:
        return None
    start_ft = trace_start_filetime(etl)
    if start_ft is None:
        return None
    qpc0, hz, ft0 = seg["clock"]
    tid = seg["threads"][-1]

    def us(qpc):
        return (qpc - qpc0) / hz * 1e6 + (ft0 - start_ft) / 10

    todo = []
    for s in seg["slow"]:
        if s["qpc"]:
            end = us(s["qpc"])
            ran = ms_of(*s["ran"], 0)
            todo.append(("slow", {**s, "ran_ms": ran}, (end - s["wall"] * 1000 - 1000, end + 500)))
    for w in sorted(seg["wobbles"], key=lambda w: -w["interval"])[:top] + [g for g in seg["gaps"] if g["qpc"]]:
        end = us(w["qpc"])
        start = end - w.get("took", 0) * 1000
        prev_start = start - (w.get("interval") or w["wall"]) * 1000
        todo.append(("wobble", w, (prev_start - 1000, end + 500)))
    out = []
    tmp = folder / "dump-window.csv"
    for i, (kind, ev, win) in enumerate(todo):
        print(f"  {folder.name}: window {i + 1}/{len(todo)} ({kind} at {ev['t'][11:19]})", flush=True)
        rows = parse_dump(dump(etl, max(0, win[0]), win[1], tmp))
        out.append({"kind": kind, "t": ev["t"], **classify(kind, ev, rows, tid, win)})
    tmp.unlink(missing_ok=True)
    (folder / "trace-cases.json").write_text(json.dumps(out, indent=1))
    return out


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        sys.exit(2)
    run = Path(sys.argv[1])
    use_trace = "--trace" in sys.argv
    top = int(sys.argv[sys.argv.index("--top") + 1]) if "--top" in sys.argv else 30
    folders = [run] if (run / "health.jsonl").exists() else sorted(p for p in run.iterdir() if (p / "health.jsonl").exists())
    if not folders:
        print(f"no health.jsonl in {run} or its folders")
        sys.exit(1)
    report, results = [], []
    for f in folders:
        seg = read_health(f / "health.jsonl")
        cases = trace_cases(f, seg, top) if use_trace else None
        lines, res = summarise(f.name, seg, cases)
        (f / "summary.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
        report += lines + [""]
        results.append(res)
    # A against B: the segments by the letter their name starts with
    groups = defaultdict(list)
    for r in results:
        groups[r["name"][:1]].append(r)
    if len(groups) > 1:
        report.append("Compared (segments grouped by their first letter):")
        for k, rs in sorted(groups.items()):
            mins = sum(r["minutes"] for r in rs) or 1
            drop = sum(r["dropouts"] for r in rs)
            o15 = sum(r["over15"] for r in rs)
            wc = Counter()
            for r in rs:
                wc.update(r["wobble_classes"])
            tc = Counter()
            for r in rs:
                tc.update(r["trace_cases"] or {})
            line = f"  {k} ({', '.join(r['name'] for r in rs)}; {mins:.0f} min): dropouts {drop} ({drop / mins * 60:.2f}/h), over 1.5 periods {o15} ({o15 / mins * 60:.0f}/h)"
            if wc:
                line += "; wobbles " + ", ".join(f"{a} {b}" for a, b in wc.most_common())
            if tc:
                line += "; trace cases " + ", ".join(f"{a} {b}" for a, b in sorted(tc.items()))
            report.append(line)
    text = "\n".join(report) + "\n"
    (run / "summary.txt").write_text(text, encoding="utf-8")
    print(text)


if __name__ == "__main__":
    main()
