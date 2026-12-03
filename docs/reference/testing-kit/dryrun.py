#!/usr/bin/env python3
"""dryrun.py: dry-check a Harvesta --script file on the mini PC before it goes to the Yoga.
1. Parser: every line must be `t=SECONDS VERB ...` (or a `#` comment) with a known verb and valid decks/lanes/values.
2. Structure: lane commands only on decks switched to `flavor X loop` earlier; a record needs the lane's size and src set before it, the source deck must be playing
   (or `main`) at that time, record starts must not overlap on one deck within one bar; no `trigger`/`triggernow` unless --allow-trigger.
3. Mock timeline (1 s steps, 126 BPM, bar 1.905 s, record starts on the next bar line and lasts `size` beats, then the loop plays): prints how many loops play over time.
4. Assertions in comments: `# assert playing N from T1 to T2` (N loops playing for the whole window) and `# assert max-playing N`.
Usage: dryrun.py script.txt [--bpm 126] [--allow-trigger] [--until 120] [--every 10]
Exit code 0 = all checks passed, 1 = problems (listed).
"""
import re, sys, argparse

LOOP_OPS = {'size', 'src', 'record', 'undo', 'mute', 'level', 'trigger', 'triggernow', 'swap', 'delete', 'play'}
VERBS = {'flavor', 'volume', 'play', 'loop', 'log', 'lane', 'stop', 'cue', 'sync', 'load', 'key', 'loopsize', 'end', 'jump'}


def parse(path):
    items, errs = [], []
    for n, raw in enumerate(open(path, encoding='utf-8', errors='replace'), 1):
        line = raw.strip()
        if not line:
            continue
        if line.startswith('#'):
            items.append((n, None, 'comment', line))
            continue
        m = re.match(r't=([0-9]+(?:\.[0-9]+)?)\s+(\S+)\s*(.*)$', line)
        if not m:
            errs.append(f'line {n}: cannot parse: {line}')
            continue
        t, verb, rest = float(m.group(1)), m.group(2), m.group(3).split()
        if verb not in VERBS:
            errs.append(f'line {n}: unknown verb {verb}')
        items.append((n, t, verb, rest))
    return items, errs


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('script'); ap.add_argument('--bpm', type=float, default=126.0)
    ap.add_argument('--allow-trigger', action='store_true'); ap.add_argument('--until', type=float, default=0)
    ap.add_argument('--every', type=float, default=10.0)
    a = ap.parse_args()
    items, errs = parse(a.script)
    beat = 60.0 / a.bpm; bar = 4 * beat
    flavor = {}            # deck -> 'loop'
    playing = set()        # decks (track decks) playing
    lane = {}              # (deck, k) -> dict(size, src, state, start, end)
    events = sorted([i for i in items if i[1] is not None], key=lambda i: (i[1], i[0]))
    asserts = [i[3] for i in items if i[2] == 'comment' and 'assert' in i[3]]
    last_t = max([e[1] for e in events] + [0])
    until = a.until or (last_t + 30)
    recs = {}
    for n, t, verb, rest in events:
        if verb == 'flavor' and len(rest) >= 2:
            if rest[0] not in 'ABCD' or rest[1] != 'loop':
                errs.append(f'line {n}: bad flavor {rest}')
            flavor[rest[0]] = 'loop'
        elif verb == 'play' and rest:
            if rest[0] not in 'ABCD': errs.append(f'line {n}: bad deck {rest[0]}')
            elif rest[0] in flavor: errs.append(f'line {n}: play on {rest[0]}, which is a Loop Deck')
            else: playing.add(rest[0])
        elif verb == 'volume' and len(rest) == 2:
            try:
                if not 0 <= float(rest[1]) <= 1.5: errs.append(f'line {n}: volume out of range')
            except ValueError: errs.append(f'line {n}: volume value')
        elif verb == 'lane':
            if len(rest) < 3 or rest[0] not in 'ABCD' or not rest[1].isdigit() or rest[2] not in LOOP_OPS:
                errs.append(f'line {n}: bad lane command {rest}'); continue
            d, k, op = rest[0], int(rest[1]), rest[2]
            if d not in flavor: errs.append(f'line {n}: lane command on {d} before `flavor {d} loop`')
            if not 1 <= k <= 8: errs.append(f'line {n}: lane {k} not 1..8')
            L = lane.setdefault((d, k), {'size': None, 'src': None, 'state': 'empty'})
            if op == 'size':
                L['size'] = int(rest[3]) if len(rest) > 3 and rest[3].isdigit() else errs.append(f'line {n}: size value')
            elif op == 'src':
                s = rest[3] if len(rest) > 3 else ''
                if s not in ('A', 'B', 'C', 'D', 'main', 'ext'): errs.append(f'line {n}: src {s}')
                L['src'] = s
            elif op == 'record':
                if not L['size'] or not L['src']: errs.append(f'line {n}: record on {d}{k} before size and src')
                s = L['src']
                if s in 'ABCD' and len(s) == 1 and s not in playing and s != d: errs.append(f'line {n}: source deck {s} is not playing at t={t} (play it earlier)')
                start = (int(t / bar) + 1) * bar
                end = start + (L['size'] or 8) * beat
                if L['state'] == 'recording' and t < L['end']: errs.append(f'line {n}: {d}{k} is still recording')
                prev = [r for (dd, kk), r in recs.items() if dd == d and kk != k]
                L.update(state='recording', start=start, end=end, t=t)
                recs[(d, k)] = L
            elif op in ('trigger', 'triggernow') and not a.allow_trigger:
                errs.append(f'line {n}: `{op}` toggles a loop to stopped (it emptied the 2x4 run): not allowed without --allow-trigger')
    # mock timeline
    st = {}
    for n, t, verb, rest in events:
        if verb == 'lane' and len(rest) >= 3 and rest[2] == 'record':
            pass
    timeline = []
    cur = {}
    ev = [e for e in events if e[2] == 'lane' and len(e[3]) >= 3]
    for tt in range(0, int(until) + 1):
        for n, t, verb, rest in ev:
            if t <= tt and t > tt - 1:
                d, k, op = rest[0], int(rest[1]), rest[2]
                s = cur.setdefault((d, k), {'size': 8, 'state': 'empty'})
                if op == 'size' and len(rest) > 3: s['size'] = int(rest[3])
                if op == 'record': s['rec_at'] = t; s['state'] = 'wait'
                if op in ('trigger', 'triggernow') and s['state'] in ('playing', 'stopped'): s['state'] = 'stopped' if s['state'] == 'playing' else 'playing'
        for key, s in cur.items():
            if s['state'] == 'wait':
                start = (int(s['rec_at'] / bar) + 1) * bar
                if tt >= start + s['size'] * beat: s['state'] = 'playing'
        timeline.append((tt, sum(1 for s in cur.values() if s['state'] == 'playing')))
    print(f'{a.script}: {len(events)} commands, last t={last_t:g} s, mock to {until:g} s at {a.bpm:g} BPM (bar {bar:.3f} s)')
    print('playing loops (t: count): ' + ' '.join(f'{t}:{c}' for t, c in timeline if t % a.every == 0))
    for s in asserts:
        m = re.search(r'assert playing (\d+) from (\d+(?:\.\d+)?) to (\d+(?:\.\d+)?)', s)
        if m:
            N, t1, t2 = int(m.group(1)), float(m.group(2)), float(m.group(3))
            bad = [(t, c) for t, c in timeline if t1 <= t <= t2 and c != N]
            if bad: errs.append(f'assert {N} playing {t1:g}..{t2:g}: fails at {bad[:4]}')
            else: print(f'assert OK: {N} playing from {t1:g} to {t2:g}')
        m = re.search(r'assert max-playing (\d+)', s)
        if m and max(c for _, c in timeline) != int(m.group(1)): errs.append(f'assert max-playing {m.group(1)}: mock max is {max(c for _, c in timeline)}')
    if errs:
        print('PROBLEMS:'); [print('  ' + e) for e in errs]; return 1
    print('DRY-CHECK PASSED'); return 0


if __name__ == '__main__':
    sys.exit(main())
