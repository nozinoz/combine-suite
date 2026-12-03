import csv, numpy as np, itertools
R = list(csv.DictReader(open('bench.csv')))
def f(r, k): return float(r[k])
def i(r, k): return int(r[k])
def compat(a, b):  # same key, relative, or a fifth up/down (the Key Match rule's neighbours), both 0..23
    if a < 0 or b < 0: return False
    ma, mb = a >= 12, b >= 12
    pa, pb = a % 12, b % 12
    if ma != mb: pb = (pb - 3) % 12 if ma and not mb else (pb + 3) % 12   # map b into a's mode (relative)
    d = (pb - pa) % 12
    return d in (0, 7, 5)
rows = [r for r in R if i(r, 'song_key') >= 0]
print('clips with a song key', len(rows), 'of', len(R))
def stats(sel, var, floor, margin, flat=9):
    n = shown = ok = cp = 0
    for r in sel:
        n += 1; k = i(r, 'v' + var); b = f(r, 'best' + var); s = f(r, 'sec' + var); fl = f(r, 'flat' + var)
        if k < 0 or b < floor or (b - s) < margin or fl > flat: continue
        shown += 1; ok += k == i(r, 'song_key'); cp += compat(k, i(r, 'song_key'))
    return n, shown, ok, cp
print('\nNO thresholds (every clip shows its best guess): exact vs song key, compatible; by bars and variant')
for var in ('16', '8', '4'):
    for bars in (1, 2, 4, 8):
        sel = [r for r in rows if i(r, 'bars') == bars]
        n, sh, ok, cp = stats(sel, var, 0, 0)
        print('var%2s bars %d n=%d exact %.1f%% compat %.1f%%' % (var, bars, n, 100 * ok / sh, 100 * cp / sh))
print('\nbest16 distribution (correct vs wrong), 4 bars:')
for var in ('16', '8', '4'):
    sel = [r for r in rows if i(r, 'bars') == 4]
    c = [f(r, 'best' + var) for r in sel if i(r, 'v' + var) == i(r, 'song_key')]; w = [f(r, 'best' + var) for r in sel if i(r, 'v' + var) != i(r, 'song_key')]
    print(var, 'median best correct %.3f wrong %.3f; margin correct %.3f wrong %.3f' % (np.median(c), np.median(w), np.median([f(r, 'best' + var) - f(r, 'sec' + var) for r in sel if i(r, 'v' + var) == i(r, 'song_key')]), np.median([f(r, 'best' + var) - f(r, 'sec' + var) for r in sel if i(r, 'v' + var) != i(r, 'song_key')])))
print('\nGrid (variant 16k with repeat): floor, margin -> shown% / exact among shown, for all bar lengths')
for floor in (0.0, 0.5, 0.6, 0.7, 0.8):
    for margin in (0.0, 0.01, 0.02, 0.04, 0.06):
        line = []
        for bars in (1, 2, 4, 8):
            sel = [r for r in rows if i(r, 'bars') == bars]; n, sh, ok, cp = stats(sel, '16', floor, margin)
            line.append('%d bar: shown %3.0f%% exact %3.0f%% cmp %3.0f%%' % (bars, 100 * sh / n, 100 * ok / max(sh, 1), 100 * cp / max(sh, 1)))
        print('floor %.2f margin %.2f | ' % (floor, margin) + ' | '.join(line))

print('\n=== chosen-setting comparison (floor 0.60) ===')
def rel(a, b):
    if a < 0 or b < 0: return False
    return a == b or (a < 12 and b >= 12 and (a + 9) % 12 == b - 12) or (a >= 12 and b < 12 and (b + 9) % 12 == a - 12)
def st2(sel, var, floor, margin):
    n = sh = ok = rl = cp = 0
    for r in sel:
        n += 1; k = i(r, 'v' + var); b = f(r, 'best' + var); s = f(r, 'sec' + var)
        if k < 0 or b < floor or b - s < margin: continue
        sh += 1; t = i(r, 'song_key'); ok += k == t; rl += rel(k, t); cp += compat(k, t)
    return n, sh, ok, rl, cp
for margin in (0.015, 0.02, 0.03):
    for var in ('16', '8', '4'):
        line = []
        for bars in (1, 2, 4, 8):
            sel = [r for r in rows if i(r, 'bars') == bars]; n, sh, ok, rl, cp = st2(sel, var, 0.6, margin)
            line.append('%db: NOKEY %3.0f%% exact %3.0f%% same/rel %3.0f%% cmp %3.0f%%' % (bars, 100 * (1 - sh / n), 100 * ok / max(sh, 1), 100 * rl / max(sh, 1), 100 * cp / max(sh, 1)))
        print('margin %.3f var%2s | ' % (margin, var) + ' | '.join(line))
print('\nper tempo band, var16 floor .6 margin .02 (NOKEY / exact / same-or-relative):')
for lo, hi in ((90, 110), (125, 140), (160, 175)):
    line = []
    for bars in (1, 2, 4, 8):
        sel = [r for r in rows if i(r, 'bars') == bars and lo <= f(r, 'bpm') <= hi]; n, sh, ok, rl, cp = st2(sel, '16', 0.6, 0.02)
        line.append('%db %3.0f/%3.0f/%3.0f' % (bars, 100 * (1 - sh / n), 100 * ok / max(sh, 1), 100 * rl / max(sh, 1)))
    print('%d-%d BPM | ' % (lo, hi) + ' | '.join(line))
print('\nrepeat-count check (secs of clip < 7.4 is tiled): var16 with margin .02, grouped by clip seconds')
for lo, hi in ((0, 2), (2, 4), (4, 7.4), (7.4, 12), (12, 30)):
    sel = [r for r in rows if lo <= f(r, 'secs') < hi]
    if sel:
        n, sh, ok, rl, cp = st2(sel, '16', 0.6, 0.02); print('%4.1f-%4.1f s n=%d NOKEY %3.0f%% exact %3.0f%% same/rel %3.0f%%' % (lo, hi, n, 100 * (1 - sh / n), 100 * ok / max(sh, 1), 100 * rl / max(sh, 1)))
