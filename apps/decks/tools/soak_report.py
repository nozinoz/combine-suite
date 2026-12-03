"""Pass or fail for the unattended soak run (HV-013 a), from Harvesta's health log and
laptop-run's stats.csv.

    python tools/soak_report.py <health-*.jsonl> [<run folder with stats.csv and exit.txt>]

The bar (agreed 5 Nov 2026), for a 3-hour run; shorter runs scale the time windows:
  1. zero dropouts: no callback more than 2 periods after the one before (gaps; the user moved
     the bar from 1.5 periods on 5 Nov 2026: the Xone:DB2's normal USB jitter passes 1.5), no
     stall or device reopen;
  2. headroom: slowest callback under 50 % of a period, average under 10 %;
  3. CPU flat: the last 30 minutes average within +-20 % of minutes 10-40;
  4. memory flat: private memory, less the loaded tracks' samples (tracks_mb; agreed 6 Nov 2026),
     grows at most 50 MB from minute 15 to the end, handles at most 5 %, threads level;
  5. no crash: the soak ended by itself and the app exited cleanly.
"""
import csv
import json
import sys
from datetime import datetime
from pathlib import Path


def read_health(path):
    status, events = [], []
    for line in Path(path).read_text(encoding="utf-8", errors="replace").splitlines():
        try:
            o = json.loads(line)
        except json.JSONDecodeError:
            continue
        (events if "event" in o else status).append(o)
    return status, events


def when(o):
    return datetime.fromisoformat(o["t"])


def mean(xs):
    return sum(xs) / len(xs) if xs else float("nan")


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    status, events = read_health(sys.argv[1])
    run = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    start = next((e for e in events if e["event"] == "soak_start"), None)
    end = next((e for e in events if e["event"] == "soak_end"), None)
    if not start:
        sys.exit("No soak_start in this health log.")
    t0 = when(start)
    t1 = when(end) if end else when(status[-1])
    span = (t1 - t0).total_seconds()
    k = span / (180 * 60)  # time windows scale with the run's length
    win = [s for s in status if t0 <= when(s) <= t1]
    results = []

    def check(name, ok, detail):
        results.append((name, ok, detail))

    period = max((s.get("period_ms", 0) for s in win), default=0) or float("nan")
    first, last = win[0], win[-1]
    gaps15 = last.get("gaps_15", 0) - first.get("gaps_15", 0)
    gaps2 = last["gaps"] - first["gaps"]
    stalls = last["stalls"] - first["stalls"]
    reopen = [e for e in events if t0 < when(e) <= t1 and e["event"] in ("device_opened", "device_returned", "reopen_failed", "engine_lost", "open_failed")]
    # HV-032: a silence the stream rode out without a reopen (it is in gaps2 as well)
    ridden = [e for e in events if t0 < when(e) <= t1 and e["event"] == "stream_gap" and "callbacks back" in e.get("detail", "")]
    gap_max = max((s.get("interval_max_ms", 0) for s in win), default=0)
    check("1. Zero dropouts", gaps2 == 0 and stalls == 0 and not reopen and not ridden,
          f"{gaps2} intervals over 2 periods ({gaps15} over 1.5), longest {gap_max:.2f} ms; {stalls} stalls; {len(ridden)} silences ridden out; {len(reopen)} device events")
    for e in ridden:
        print(f"     ridden out at {e['t']}: {e['detail']}")
    # HV-032 (from v0.4.1): callback gaps over 30 ms, the cheapest warning of a DB2 stall; slow
    # callbacks and late health ticks, with their processors (a whole-machine stop or one core held)
    for e in (e for e in events if t0 < when(e) <= t1 and e["event"] in ("callback_gap", "slow_callback", "sampler_late", "witness", "witness_late", "witness_spin_gap")):
        print(f"     {e['event'].replace('_', ' ')} at {e['t']}: {e['detail']}")

    cb_max = max(s["cb_max_ms"] for s in win)
    cb_mean = mean([s["cb_mean_ms"] for s in win if s["callbacks"]])
    check("2. Audio headroom", cb_max < 0.5 * period and cb_mean < 0.1 * period,
          f"slowest {cb_max:.2f} ms (limit {0.5 * period:.2f}), average {cb_mean:.3f} ms (limit {0.1 * period:.2f}); period {period:.2f} ms")

    rows = []
    if run and (run / "stats.csv").exists():
        with open(run / "stats.csv", newline="") as f:
            for r in csv.DictReader(f):
                t = datetime.fromisoformat(r["time"])
                if t0 <= t <= t1:
                    rows.append(((t - t0).total_seconds(), r))
    if rows:
        def between(a, b, col):
            return [float(r[col]) for s, r in rows if a <= s <= b]
        base = mean(between(10 * 60 * k, 40 * 60 * k, "cpu_percent"))
        tail = mean(between(span - 30 * 60 * k, span, "cpu_percent"))
        check("3. CPU flat", abs(tail - base) <= 0.2 * base,
              f"minutes 10-40 {base:.1f} %, last 30 min {tail:.1f} % ({(tail / base - 1) * 100:+.0f} %)" + ("" if k > 0.99 else f" (windows scaled x{k:.2f})"))
        m0 = [r for s, r in rows if s >= 15 * 60 * k]
        if m0:
            a, b = m0[0], m0[-1]
            grow = float(b["private_mb"]) - float(a["private_mb"])
            h = (int(b["handles"]) - int(a["handles"])) / max(1, int(a["handles"]))
            th = int(b["threads"]) - int(a["threads"])
            # the samples of the loaded tracks at those times (health logs from v0.4 on): longer
            # tracks on the decks take more memory without a leak
            tracks = {s["t"]: s["tracks_mb"] for s in win if "tracks_mb" in s}
            ta, tb = tracks.get(a["time"]), tracks.get(b["time"])
            if ta is None or tb is None:
                # an older health log: the whole private memory is judged
                judged, net = grow, " (no tracks_mb in this health log: judged without subtracting the tracks)"
            else:
                # agreed 6 Nov 2026: the growth net of the loaded tracks is judged
                judged = grow - (tb - ta)
                net = f"; loaded tracks {ta:.0f} -> {tb:.0f} MB, net {judged:+.1f} MB (judged)"
            check("4. Memory flat", judged <= 50 and h <= 0.05 and th <= 2,
                  f"private {a['private_mb']} -> {b['private_mb']} MB ({grow:+.1f}){net}, handles {h * 100:+.1f} %, threads {th:+d}")
    else:
        check("3. CPU flat", False, "no stats.csv (start the soak with tools/laptop-run.ps1)")
        check("4. Memory flat", False, "no stats.csv")

    exit_txt = (run / "exit.txt").read_text().strip() if run and (run / "exit.txt").exists() else ""
    clean = end is not None and "time is up" in end["detail"] and (not run or "exit code 0" in exit_txt)
    check("5. No crash", clean, (end["detail"] if end else "no soak_end: the run did not finish") + (f"; {exit_txt}" if exit_txt else ""))

    print(f"Soak {t0:%Y-%m-%d %H:%M} to {t1:%H:%M} ({span / 60:.0f} min): {start['detail']}")
    for name, ok, detail in results:
        print(f"  {'PASS' if ok else 'FAIL'}  {name}: {detail}")
    passed = all(ok for _, ok, _ in results)
    print("RESULT:", "PASS" if passed else "FAIL")
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
