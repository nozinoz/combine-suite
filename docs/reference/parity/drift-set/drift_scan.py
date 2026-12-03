"""Drift scan for the dynamic-grid test set (HV-123, spec dynamic-grid-1.2.md section 4).

For every track in grid-sync-verify-manifest.tsv:
  1. decode to mono 22.05 kHz with ffmpeg (read only), put it on Traktor's timeline (same shift as phase_ref.py);
  2. onset-strength envelope: log-magnitude spectral flux, 1024 FFT, hop 128 (5.8 ms);
  3. in 16 s windows with an 8 s hop, fold the envelope on Traktor's constant grid (period 60/BPM, first beat at the
     marker). The phase of the folded envelope is the offset of the real beats from the grid, in ms;
  4. the offset over time is the grid error. Its slope is the local tempo.
Run:  python -I drift_scan.py [--only 212,5] [--jobs 8] [--out DIR]
(numpy only; writes drift-scan.csv and drift-raw.json.) Music is only read (ffmpeg pipe), never written.
"""
import sys, os, site, math, json, csv, subprocess, argparse, collections, re
try:
    import numpy as np
except ImportError:                                  # -I drops the user site where numpy lives
    sys.path.append(site.getusersitepackages()); import numpy as np
from concurrent.futures import ProcessPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
MANIFEST = os.path.join(HERE, '..', 'grid-sync-verify-manifest.tsv')
# The manifest's paths are the laptop's. This PC holds byte-identical copies named NNN.ext in manifest order (sizes checked).
AUDIO = 'C:/Users/nosta/HarvestaTestAudio'
SR = 22050
NFFT, HOP = 1024, 128
BAND = (2, 8)          # FFT bins: about 43 to 170 Hz, where the kick lives (offbeat hats otherwise pull the phase half a beat)
WIN_S, HOP_S = 16.0, 8.0
# thresholds
GROW_MS = 20.0          # DRIFTS: grid error creeps by at least this, net (phase jumps not counted)
BORDER_MS = 12.0        # net creep between BORDER and GROW: UNSURE
BEND_MS = 25.0          # creep that goes up and back by this much with no net change: UNSURE
TEMPO_BPM = 0.30        # DRIFTS: local tempo off the median by more than this, sustained
SUSTAIN = 4             # ... for this many 8 s steps in a row
SMALL_MS_PER_S = 1.0    # a step between windows smaller than this (ms per second of gap, so 8 ms for 8 s) is drift; bigger is a phase jump
MIN_SHARP = 2.5         # a window counts only if the fold peak is this many times the fold mean
MAX_JUMPS = 2           # a sure drift has at most this many phase jumps, and none that undo it
MIN_REL_FRAC = 0.5      # fewer reliable windows than this: UNSURE


def mp3_traktor_shift(path):
    """Samples of silence Traktor's timeline has in front of ffmpeg's gapless decode (copied from rea/tempo-cnn/phase_ref.py)."""
    with open(path, 'rb') as fh:
        b = fh.read(1 << 18)
    p = 0
    if b[:3] == b'ID3':
        sz = (b[6] << 21) | (b[7] << 14) | (b[8] << 7) | b[9]
        p = 10 + sz + (10 if b[5] & 0x10 else 0)
    while p + 4 < len(b) and not (b[p] == 0xFF and (b[p + 1] & 0xE0) == 0xE0): p += 1
    if p + 200 > len(b): return 0
    mpeg1 = ((b[p + 1] >> 3) & 3) == 3
    mono = (b[p + 3] >> 6) == 3
    side = (17 if mono else 32) if mpeg1 else (9 if mono else 17)
    tag = b[p + 4 + side:p + 8 + side] in (b'Xing', b'Info') or b[p + 36:p + 40] == b'VBRI'
    if not tag: return 0
    frame = b[p:p + 2048]
    delay = 0
    for enc in (b'LAME', b'Lavc', b'Lavf'):
        q = frame.find(enc)
        if q >= 0:
            delay = ((frame[q + 21] << 4) | (frame[q + 22] >> 4)) + 529
            break
    return delay + (1152 if mpeg1 else 576)


def decode(path):
    pr = subprocess.run(['ffprobe', '-v', 'error', '-select_streams', 'a:0', '-show_entries', 'stream=sample_rate',
                         '-of', 'csv=p=0', path], capture_output=True, text=True)
    rate = int(pr.stdout.strip().split(',')[0])
    raw = subprocess.run(['ffmpeg', '-v', 'error', '-i', path, '-map', '0:a:0', '-f', 'f32le', '-ac', '1', '-ar', str(SR), '-'],
                         capture_output=True).stdout
    x = np.frombuffer(raw, np.float32)
    shift = mp3_traktor_shift(path) if path.lower().endswith('.mp3') else 0
    lead = shift / rate                                     # seconds of silence in Traktor's timeline
    return x, lead


def onset_envelope(x):
    """log-magnitude spectral flux over the BAND bins. Returns (env, frame_times_s)."""
    n = (len(x) - NFFT) // HOP + 1
    if n < 100: return None, None
    win = np.hanning(NFFT).astype(np.float32)
    env = np.zeros(n, np.float32)
    prev = None
    B = 3000
    for s in range(0, n, B):
        e = min(n, s + B)
        idx = (np.arange(s, e)[:, None] * HOP + np.arange(NFFT)[None, :])
        fr = x[idx] * win
        mag = np.log1p(30.0 * np.abs(np.fft.rfft(fr, axis=1))[:, BAND[0]:BAND[1]]).astype(np.float32)
        if prev is None:
            d = np.maximum(mag[1:] - mag[:-1], 0).sum(axis=1)
            env[s + 1:e] = d
        else:
            mm = np.vstack([prev, mag])
            d = np.maximum(mm[1:] - mm[:-1], 0).sum(axis=1)
            env[s:e] = d
        prev = mag[-1:]
    # remove the slow part (0.5 s moving mean) so loud sections don't swamp quiet ones
    k = int(0.5 * SR / HOP)
    c = np.cumsum(np.concatenate([[0], env]))
    ma = (c[k:] - c[:-k]) / k
    ma = np.concatenate([np.full(k // 2, ma[0]), ma, np.full(len(env) - len(ma) - k // 2, ma[-1])])
    env = np.maximum(env - ma, 0)
    t = (np.arange(n) * HOP + NFFT / 2) / SR
    return env, t


def window_phases(env, t, lead, bpm, marker_ms):
    """Per window: centre time, candidate offsets of the beats from the constant grid, sharpness and energy.
    The fold is a histogram of the envelope by position in the beat (2.5 ms bins), smoothed. Its peaks (up to 6, at least
    a fifth of the highest) are the candidates; each offset is the centroid around its peak (ms, + = audio beat later than the grid).
    Which candidate is the kick is decided later by tracking (a drifting kick moves slowly; a bass swell is a second peak)."""
    P = 60.0 / bpm
    m = marker_ms / 1000.0
    nb = int(min(480, max(100, round(P * 1000 / 2.5))))
    pos = ((t + lead - m) / P) % 1.0
    bi = (pos * nb).astype(np.int64) % nb
    wins = []
    total = t[-1]
    a = 0.0
    k = np.arange(-3, 4)
    while a + WIN_S <= total + 1e-9:
        i0 = np.searchsorted(t, a); i1 = np.searchsorted(t, a + WIN_S)
        e = env[i0:i1]
        h = np.bincount(bi[i0:i1], weights=e, minlength=nb).astype(np.float64)
        hs = np.convolve(np.concatenate([h[-2:], h, h[:2]]), np.ones(3) / 3, 'same')[2:-2]
        mean = hs.mean()
        cands = []
        if mean > 0:
            mx = hs.max()
            loc = np.where((hs >= np.roll(hs, 1)) & (hs > np.roll(hs, -1)) & (hs >= 0.2 * mx))[0]
            loc = loc[np.argsort(-hs[loc])][:6]
            for pk in loc:
                w = hs[(pk + k) % nb]
                off = (pk + (w * k).sum() / w.sum() + 0.5) / nb
                cands.append((((off + 0.5) % 1.0 - 0.5) * P * 1000.0, float(hs[pk] / mx)))
        wins.append(dict(t=a + WIN_S / 2, cands=cands, sharp=float(hs.max() / mean) if mean > 0 else 0.0,
                         en=float(e.mean()) if len(e) else 0.0))
        a += HOP_S
    return wins, P * 1000.0


def track_kick(wins, Pms):
    """Viterbi over the reliable windows: pick one candidate per window. Cost = weak peak + a jump from the previous window
    (the beat phase of a real track moves slowly). Returns the unwrapped offsets."""
    n = len(wins)
    cost = [None] * n; back = [None] * n
    for i, w in enumerate(wins):
        c = w['cands']
        un = np.array([2.0 * (1.0 - h) for _, h in c])
        if i == 0:
            cost[i] = un; back[i] = np.full(len(c), -1)
        else:
            pc = wins[i - 1]['cands']
            cc = np.zeros(len(c)); bb = np.zeros(len(c), int)
            for j, (o, _) in enumerate(c):
                tr = np.array([(((o - po) + Pms / 2) % Pms - Pms / 2) / 20.0 for po, _ in pc])
                tot = cost[i - 1] + tr * tr
                bb[j] = int(np.argmin(tot)); cc[j] = tot[bb[j]] + un[j]
            cost[i] = cc; back[i] = bb
    j = int(np.argmin(cost[-1])); path = [0] * n
    for i in range(n - 1, -1, -1):
        path[i] = j; j = back[i][j] if i > 0 else -1
    O = np.array([wins[i]['cands'][path[i]][0] for i in range(n)])
    for i in range(1, n):
        O[i] = O[i - 1] + (((O[i] - O[i - 1]) + Pms / 2) % Pms - Pms / 2)
    return O


def theil_sen(x, y):
    n = len(x)
    if n < 3: return 0.0
    ii, jj = np.triu_indices(n, 1)
    dx = x[jj] - x[ii]
    ok = dx > 0
    return float(np.median((y[jj][ok] - y[ii][ok]) / dx[ok]))


def measure(args):
    """Slow part: decode and track. Returns the raw offset series (T seconds, O ms) of the reliable windows."""
    idx, orig, bpm, marker_ms, fmt = args
    path = '%s/%03d.%s' % (AUDIO, idx, fmt)
    r = dict(idx=idx, bpm=bpm)
    try:
        x, lead = decode(path)
        env, t = onset_envelope(x)
        if env is None:
            r['err'] = 'track too short'; return r
        wins, Pms = window_phases(env, t, lead, bpm, marker_ms)
        en_med = float(np.median([w['en'] for w in wins]))
        rel = np.array([w['en'] > 0.25 * en_med and w['sharp'] >= MIN_SHARP and len(w['cands']) > 0 for w in wins])
        r.update(dur_s=round(float(t[-1]), 1), n_win=len(wins), rel_frac=round(float(rel.mean()), 2),
                 conf_med=round(float(np.median([w['sharp'] for w in wins])), 2), Pms=Pms)
        if rel.sum() >= 6:
            rw = [w for w, k in zip(wins, rel) if k]
            O = track_kick(rw, Pms)
            r['T'] = [round(w['t'], 1) for w in rw]; r['O'] = [round(float(o), 1) for o in O]
    except Exception as ex:
        r['err'] = repr(ex)
    return r


def runmed(v, k):
    h = k // 2
    return np.array([np.median(v[max(0, i - h):i + h + 1]) for i in range(len(v))])


def classify(r):
    """Fast part: from the raw series to the numbers and the class. Safe to re-run on the saved raw file.
    The grid error moves in two ways. A drift is many small steps the same way (a few ms a window). A phase jump is one big
    step (a breakdown, a section where another layer carries the beat, the tracker changing peak). Only the small steps are
    summed, so a jump never counts as drift: creep(t) = running sum of the small steps, and the drift score is its spread."""
    r = dict(r)
    bpm = r['bpm']
    if 'err' in r:
        r.update(cls='UNSURE', why='error: ' + r['err']); return r
    if 'T' not in r or r['rel_frac'] < MIN_REL_FRAC:
        r.update(cls='UNSURE', why='weak or irregular beat (reliable windows %.0f%%)' % (100 * r['rel_frac'])); return r
    T = np.array(r['T']); O = np.array(r['O'])
    S = runmed(O, 5)                                        # against spikes of one or two bad windows
    n = len(S)
    med3 = lambda a, b: float(np.median(S[a:b]))
    e_start, e_mid, e_end = med3(0, 3), med3(max(0, n // 2 - 1), n // 2 + 2), med3(n - 3, n)
    dT = np.diff(T)
    d = np.diff(S)
    small = np.abs(d) <= SMALL_MS_PER_S * dT                # a step is small if it moves less than 1 ms per second
    n_jumps = int((~small).sum())
    jump_sum = float(d[~small].sum())
    ds = np.where(small, d, 0.0)
    C = np.concatenate([[0.0], np.cumsum(ds)])              # creep
    creep_p2p = float(C.max() - C.min())
    net = float(C[-1])
    tspan = float(T[-1] - T[0])
    slope = net / tspan if tspan > 0 else 0.0               # ms per second, from the small steps only
    # local tempo: creep over 5 windows (about 40 s) -> slope -> tempo (a beat arriving later means a slower tempo)
    lt = []
    for i in range(n):
        lo, hi = max(0, i - 2), min(n - 1, i + 2)
        if hi - lo >= 3 and T[hi] > T[lo]:
            lt.append(bpm / (1.0 + (C[hi] - C[lo]) / (T[hi] - T[lo]) / 1000.0))
    lt = np.array(lt) if lt else np.array([bpm])
    lt_med = float(np.median(lt))
    run = mx = 0
    for v in np.abs(lt - lt_med) > TEMPO_BPM:
        run = run + 1 if v else 0; mx = max(mx, run)
    tempo_var = mx >= SUSTAIN
    score = creep_p2p
    r.update(local_min=round(float(lt.min()), 3), local_med=round(lt_med, 3), local_max=round(float(lt.max()), 3),
             err_start=round(e_start, 1), err_mid=round(e_mid, 1), err_end=round(e_end, 1), grow_ms=round(net, 1),
             trend_ms=round(net, 1), p2p_ms=round(float(S.max() - S.min()), 1), slope_ms_min=round(slope * 60, 2),
             jumps=n_jumps, jump_sum=round(jump_sum, 1), tempo_var=int(tempo_var), drift_score=round(score, 1))
    opposed = net * jump_sum < 0 and abs(jump_sum) >= 0.5 * abs(net)      # jumps that undo the creep: a sawtooth, not a drift
    if abs(net) >= GROW_MS and n_jumps <= MAX_JUMPS and not opposed:
        cls, why = 'DRIFTS', 'grid error creeps %.0f ms over the track (%.1f ms a minute)%s' % (net, slope * 60, '; local tempo off the median by more than %.1f BPM for %d windows in a row' % (TEMPO_BPM, SUSTAIN) if tempo_var else '')
    elif abs(net) >= GROW_MS:
        cls, why = 'UNSURE', 'grid error creeps %.0f ms (%.1f ms a minute), probable drift, but %s' % (net, slope * 60, 'phase jumps undo %.0f ms of it' % abs(jump_sum) if opposed else '%d phase jumps' % n_jumps)
    elif score >= BEND_MS:
        cls, why = 'UNSURE', 'grid error creeps %.0f ms up and back (net only %.0f ms): a bend, or noise' % (score, net)
    elif abs(net) >= BORDER_MS:
        cls, why = 'UNSURE', 'grid error creeps %.0f ms, between %d and %d ms' % (net, BORDER_MS, GROW_MS)
    elif n_jumps >= 1 and abs(e_end - e_start) >= GROW_MS:
        cls, why = 'UNSURE', '%d phase jump(s) and the grid error ends %.0f ms from where it started: an edit, a breakdown or a layer that carries the beat' % (n_jumps, e_end - e_start)
    elif n_jumps >= 1:
        cls, why = 'STEADY', 'steady between %d phase jump(s) (breakdown or another kick layer); creep %.0f ms' % (n_jumps, abs(net))
    else:
        cls, why = 'STEADY', 'grid error stays within %.0f ms' % max(score, abs(net))
    r['cls'] = cls; r['why'] = why
    return r


def load_manifest():
    rows = []
    with open(MANIFEST, encoding='utf-8') as f:
        for d in csv.DictReader(f, delimiter='\t'):
            if int(d['bytes']) < 0: continue            # idx 206 (Truant) is no longer on disk
            rows.append((int(d['idx']), d['original_path'], float(d['traktor_bpm']), float(d['grid_marker_ms']), d['format']))
    return rows


def split_name(p):
    base = os.path.splitext(os.path.basename(p))[0].replace(' [DJdownloadME.com]', '')
    base = re.sub(r'^\d{1,2}\. ', '', base)             # leading track number
    if ' - ' in base: return tuple(base.split(' - ', 1))
    return '', base


def bpm_bin(b):
    for lim in (100, 115, 120, 124, 127, 131, 140):
        if b < lim: return lim
    return 999


def select(res, man, n_drift=20, n_ctrl=40):
    """Test set: every DRIFTS, then the strongest UNSURE (a real-looking creep, not phase jumps) up to n_drift;
    n_ctrl STEADY controls with a clean beat, spread over source folder and tempo. Duplicate files are used once."""
    seen = set(); picked = []
    def key(r): return (round(r.get('dur_s', 0)), round(r['bpm'], 2))
    drifts = sorted([r for r in res if r['cls'] == 'DRIFTS'], key=lambda r: -r['drift_score'])
    for r in drifts:
        if key(r) in seen: continue
        seen.add(key(r)); picked.append((r, 'DRIFTS', r['why']))
    unsure = [r for r in res if r['cls'] == 'UNSURE' and 'probable' in r['why']]
    unsure.sort(key=lambda r: (-abs(r.get('trend_ms', 0)) if 'probable' in r['why'] else 0, -r['drift_score']))
    for r in unsure:
        if len(picked) >= n_drift: break
        if key(r) in seen: continue
        seen.add(key(r)); picked.append((r, 'UNSURE', r['why']))
    cands = [r for r in res if r['cls'] == 'STEADY' and r.get('jumps', 9) == 0 and r['drift_score'] <= 8
             and r['rel_frac'] >= 0.8 and r['conf_med'] >= 4 and key(r) not in seen and 80 <= r['bpm'] <= 180]
    folder = lambda r: man[r['idx']][1].replace('\\', '/').split('/')[-2]
    gc, bc = collections.Counter(), collections.Counter()
    ctrl = []
    while cands and len(ctrl) < n_ctrl:
        cands.sort(key=lambda r: (gc[folder(r)] * 1.0 + bc[bpm_bin(r['bpm'])] * 1.5 + r['drift_score'] / 20.0, r['idx']))
        r = cands.pop(0)
        if key(r) in seen: continue
        seen.add(key(r)); gc[folder(r)] += 1; bc[bpm_bin(r['bpm'])] += 1
        ctrl.append((r, 'STEADY', 'control: no phase jump, grid error stays within %.0f ms, clean kick (sharpness %.1f)' % (r['drift_score'], r['conf_med'])))
    return picked + ctrl


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--only'); ap.add_argument('--jobs', type=int, default=8)
    ap.add_argument('--out', default=HERE)
    ap.add_argument('--reclassify', action='store_true', help='skip decoding, reuse drift-raw.json in --out')
    a = ap.parse_args()
    rows = load_manifest()
    if a.only:
        keep = {int(v) for v in a.only.split(',')}; rows = [r for r in rows if r[0] in keep]
    raw_path = os.path.join(a.out, 'drift-raw.json')
    if a.reclassify:
        with open(raw_path, encoding='utf-8') as f: raw = json.load(f)
        keep = {x[0] for x in rows}
        raw = [r for r in raw if r['idx'] in keep]
    else:
        raw = []
        with ProcessPoolExecutor(a.jobs) as ex:
            for r in ex.map(measure, rows, chunksize=1):
                raw.append(r); print('measured', r['idx'], flush=True)
        raw.sort(key=lambda r: r['idx'])
        with open(raw_path, 'w', encoding='utf-8') as f: json.dump(raw, f)
    res = [classify(r) for r in raw]
    man = {r[0]: r for r in rows}
    cols = ['idx', 'artist', 'title', 'bpm', 'cls', 'drift_score', 'trend_ms', 'p2p_ms', 'slope_ms_min', 'local_min', 'local_med',
            'local_max', 'err_start', 'err_mid', 'err_end', 'grow_ms', 'jumps', 'rel_frac', 'conf_med', 'dur_s', 'why', 'path']
    with open(os.path.join(a.out, 'drift-scan.csv'), 'w', newline='', encoding='utf-8') as f:
        w = csv.writer(f); w.writerow(cols)
        for r in res:
            p = man[r['idx']][1]
            r['artist'], r['title'] = split_name(p); r['path'] = p
            w.writerow([r.get(c, '') for c in cols])
            print(r['idx'], r['cls'], r.get('drift_score'), r.get('slope_ms_min'), r['why'])
    if not a.only:
        pick = select(res, man)
        with open(os.path.join(a.out, 'test-set.tsv'), 'w', newline='', encoding='utf-8') as f:
            w = csv.writer(f, delimiter='\t')
            w.writerow(['index', 'artist', 'title', 'path', 'class', 'why', 'bpm', 'drift_score', 'slope_ms_min', 'role', 'local_copy'])
            for r, role, why in pick:
                w.writerow([r['idx'], r['artist'], r['title'], r['path'], r['cls'], why, r['bpm'], r['drift_score'], r.get('slope_ms_min', ''),
                            'drift' if role != 'STEADY' else 'control', '%s/%03d.%s' % (AUDIO, r['idx'], man[r['idx']][4])])
        print('test set:', sum(1 for p in pick if p[1] != 'STEADY'), 'drifting,', sum(1 for p in pick if p[1] == 'STEADY'), 'controls')


if __name__ == '__main__':
    main()
