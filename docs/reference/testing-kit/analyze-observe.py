#!/usr/bin/env python3
"""analyze-observe.py: ranks background items from one proctrace.ps1 run (with -SnapEvery).
Usage: analyze-observe.py <folder with proc-*.csv, light-*.csv, procsnap-*.csv> [--noise sshd.exe,cmd.exe,conhost.exe] [--out ranking.csv]
Per process name: CPU seconds used in the window (sum over pids of last-first snapshot; a pid first seen in the window counts from its first cpu_s),
starts (from the start trace), starts per hour, and 'steps' = seconds with a rise of >= 8 C in 5 s or total CPU > 40 % that had a start of this name within the 3 s before.
Nothing is proposed here: this only measures. The company comes from the file version of the running binary ('' = not readable)."""
import csv, glob, sys, collections, os

def newest(folder, pat):
    f = sorted(glob.glob(os.path.join(folder, pat)))
    return f[-1] if f else None

def ts(s):
    h, m, x = s.split(':'); return int(h) * 3600 + int(m) * 60 + float(x)

def main():
    a = sys.argv[1:]
    if not a: print(__doc__); return 1
    folder = a[0]
    noise = {'sshd.exe', 'cmd.exe', 'conhost.exe'}; out = None
    if '--noise' in a: noise = set(a[a.index('--noise') + 1].split(','))
    if '--out' in a: out = a[a.index('--out') + 1]
    pf, lf, sf = newest(folder, 'proc-*.csv'), newest(folder, 'light-*.csv'), newest(folder, 'procsnap-*.csv')
    P = [r for r in csv.reader(open(pf))][1:] if pf else []
    L = [r for r in csv.reader(open(lf))][1:] if lf else []
    S = [r for r in csv.reader(open(sf))][1:] if sf else []
    t0 = ts(L[0][0]) if L else 0; t1 = ts(L[-1][0]) if L else 0; hours = max((t1 - t0) / 3600.0, 1e-9)
    # CPU seconds per name from the snapshots
    first, last, comp = {}, {}, {}
    for r in S:
        try: t, name, pid, cpu = r[0], r[1], r[2], float(r[3])
        except Exception: continue
        k = (name, pid); first.setdefault(k, cpu); last[k] = cpu; comp.setdefault(name, r[5] if len(r) > 5 else '')
    cpu = collections.defaultdict(float)
    for k in last: cpu[k[0]] += max(0.0, last[k] - first[k])
    starts = collections.Counter(r[2] for r in P if r[1] == 'start' and r[2] not in noise)
    # steps: seconds with a rise >= 8 C over 5 s, or total CPU > 40 %
    steps = []
    T = [(ts(r[0]), int(r[2]) if r[2] else None, float(r[3]) if r[3] else 0.0) for r in L]
    for i in range(len(T)):
        a1, b1 = T[i][1], (T[i - 5][1] if i >= 5 else None)
        rise = a1 is not None and b1 is not None and (a1 - b1) >= 8
        if rise or T[i][2] > 40: steps.append(T[i][0])
    coinc = collections.Counter()
    st = [(ts(r[0]), r[2]) for r in P if r[1] == 'start' and r[2] not in noise]
    for s in steps:
        for t, n in st:
            if s - 3 <= t <= s: coinc[n] += 1
    names = sorted(set(cpu) | set(starts), key=lambda n: (-cpu[n], -starts[n]))
    rows = []
    for n in names:
        rows.append({'name': n, 'company': comp.get(n, ''), 'cpu_seconds': round(cpu[n], 1), 'cpu_per_hour': round(cpu[n] / hours, 1), 'starts': starts[n], 'starts_per_hour': round(starts[n] / hours, 1), 'start_within_3s_before_a_step': coinc[n]})
    print(f'window {int(t1 - t0)} s; light rows {len(L)}; steps (>=8 C in 5 s or CPU >40 %): {len(steps)}; proc rows {len(P)}; snapshots rows {len(S)}')
    print('name | company | cpu_s | cpu_s/h | starts | starts/h | near-step starts')
    for r in rows[:40]: print(' | '.join(str(r[k]) for k in ('name', 'company', 'cpu_seconds', 'cpu_per_hour', 'starts', 'starts_per_hour', 'start_within_3s_before_a_step')))
    if out:
        w = csv.DictWriter(open(out, 'w', newline='', encoding='utf-8-sig'), fieldnames=list(rows[0].keys())) if rows else None
        if w: w.writeheader(); w.writerows(rows)
    return 0

if __name__ == '__main__':
    sys.exit(main())
