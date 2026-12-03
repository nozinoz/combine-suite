"""Python reference port of the Traktor Pro 4 library beat-phase pipeline (analysis-key-beat-gain.md 5.2, 5.4, 6.5, 6.6, 7.2).

Stages (each returns plain arrays so a Rust port can be diffed stage by stage):
  load_audio   ffmpeg decode -> Traktor timeline (tagged MP3: + delay+529+tag-frame samples of silence) -> mono (L+R)*0.5
  halfband     7.2 mode 6: Kaiser(beta 8) 16-tap half-band 2:1 decimator, 44.1 kHz -> 22050 Hz
  logmag_all   6.5: 512 Hann*0.5, hop 32, unscaled FFT, |X|*2, log10(1+mag) by the bit polynomial, bins 0..79
  transients   6.5 / 5.2: coarse flux (8 fine frames back, averaged with previous), 43-frame block threshold 1.25 x mean,
               strict +-3 peak, u back-track, fine-frame snap (+-12, offset -3, current-block quirk), w1 = c / max, w2 bass step
  refine       5.4 / 6.6: 4-level tempo search, fold histogram 128..1024 bins, 0.2 triangle, variance score, 1024 master
  centroid     6.6: +-1/64 beat weighted mean offset
  bar_phase    5.4 barPhase default branch (chooses which beat of the bar; does not change the phase inside a beat)

Run:  python -I phase_ref.py   (numpy only; scipy is not installed. With -I the user site is not on sys.path, so it is
added explicitly below; nothing from the current directory is imported.)
Writes phase_ref_results.md next to this file. Audio is only read (ffmpeg pipe), never written.
DEFAULT below is the spec as written; VARIANTS change one ambiguous choice each. Best found: FFT scaled 1/N (scale=1/512), see FINDINGS.
"""
import sys, os, site, math, re, html, json, subprocess
_HERE = os.path.dirname(os.path.abspath(__file__))
try:
    import numpy as np
except ImportError:                                  # -I drops the user site where numpy lives
    sys.path.append(site.getusersitepackages()); import numpy as np
sys.path.insert(0, _HERE)
import windowrule                                    # 5.3 / 7.3 windowed tempo rule (existing port, reused for the tempo)

SR = 22050.0
DT = 256 / 22050.0                                   # 0x15ff40b44 = 0.01160998 s, one coarse frame
FINE = 32 / 22050.0                                  # one fine frame (1.4512 ms)
NML = 'C:/HvCapture/hv101/collection-carbon-4.4.1.nml'
STAGE = 'C:/HvCapture/carbon-music-stage'

# ---------------------------------------------------------------- options (defaults = the spec as written)
DEFAULT = dict(
    scale=1.0,          # input sample scale before the FFT. Spec: float audio (-1..1). AMBIGUOUS only in that the log(1+mag) is scale dependent; try 32768.
    coarse_at=7,        # coarse frame n is taken at fine frame 8n+7 (after 8 new fine frames). AMBIGUOUS: 8n is the other reading.
    nc_off=0,           # spec: "nc = 43b+i-4, global coarse index of the centre". AMBIGUOUS: if the register is pushed before the test
                        #   the centre is 43b+i-3 and nc = centre-1 (nc_off=1).
    u_shift=True,       # back-track u in {0,1,2} (decompile reading: medium)
    snap='current',     # 'current' = quirk as decoded (fine array of the block in which the peak was found); 'own' = block of idx; 'none'
    fold_weight='w1',   # fold histogram adds w1*tap (spec). 'one' = unweighted, 'w1_02' = only w1 >= 0.2
    centroid_w='tri',   # centroid weight (1-min(1,|p|*64))^2 (spec). 'tri_w1' = also times w1. 'off' = no centroid (t0 = phase0)
    bin_centre=False,   # phase0 = peak/1024*P (spec). True = (peak+0.5)/1024*P
    weight='c',         # w1 source: 'c' = thresholded coarse value at the centre (6.5 "weight = c"); AMBIGUOUS with 5.2 "w1 = the flux value":
                        #   'raw' = the coarse value before the block threshold
    phase_hist='master',# phase0 from argmax of the 1024-bin master (5.4, 6.6). 'last' = argmax of the last level's 1024-bin histogram only
    tempo_src='port',   # 'port' = refine around the 5.3 windowed tempo; 'traktor' = refine around Traktor's stored BPM
)

# ---------------------------------------------------------------- audio
def mp3_traktor_shift(path):
    """Samples of silence Traktor's timeline has in front of ffmpeg's gapless decode (grid-sync-verify.md section 2):
    LAME/Lavc delay + 529 (what gapless cuts) + one tag frame (1152 MPEG-1, 576 MPEG-2/2.5) when a Xing/Info/VBRI frame exists."""
    b = open(path, 'rb').read(1 << 18)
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
            delay = ((frame[q + 21] << 4) | (frame[q + 22] >> 4)) + 529      # ffmpeg/symphonia cut = delay + 528 + 1
            break
    return delay + (1152 if mpeg1 else 576)

def load_audio(path):
    pr = subprocess.run(['ffprobe', '-v', 'error', '-select_streams', 'a:0', '-show_entries', 'stream=sample_rate',
                         '-of', 'csv=p=0', path], capture_output=True, text=True)
    rate = int(pr.stdout.strip().split(',')[0])
    raw = subprocess.run(['ffmpeg', '-v', 'error', '-i', path, '-map', '0:a:0', '-f', 'f32le', '-ac', '2', '-'],
                         capture_output=True).stdout
    x = np.frombuffer(raw, np.float32).reshape(-1, 2)
    m = ((x[:, 0] + x[:, 1]) * np.float32(0.5)).astype(np.float32)          # 0x143172040
    shift = mp3_traktor_shift(path) if path.lower().endswith('.mp3') else 0
    if shift: m = np.concatenate([np.zeros(shift, np.float32), m])
    return m, rate, shift

def _i0(x):                                          # exact I0 (the binary uses A&S polynomials, ~1e-7 apart)
    s = 1.0; t = 1.0
    for k in range(1, 40):
        t *= (x / (2 * k)) ** 2; s += t
    return s

def halfband(x):
    """7.2 mode 6 (44.1 kHz): y[m] = 0.5*(x[c] + sum_k f(k+.5)*(x[c-1-2k]+x[c+1+2k])), c = 2m-15, zeros outside."""
    beta = 8.0
    f = np.array([np.sinc(k + 0.5) * _i0(beta * math.sqrt(max(0.0, 1 - (2 * (k + 0.5) / 16) ** 2))) / _i0(beta)
                  for k in range(8)], np.float64)
    xp = np.concatenate([np.zeros(32, np.float64), x.astype(np.float64), np.zeros(32, np.float64)])
    M = (len(x) + 1) // 2
    c = 2 * np.arange(M) - 15 + 32
    y = xp[c].copy()
    for k in range(8):
        y += f[k] * (xp[c - 1 - 2 * k] + xp[c + 1 + 2 * k])
    return (0.5 * y).astype(np.float32)

def resample_other(x, rate):
    """Rates other than 44.1/22.05 kHz: mode 1 internals not decoded (low). Plain Kaiser(8) windowed-sinc, 8 zero crossings, linear phase interp."""
    ratio = SR / rate; n_out = int(len(x) * ratio); fc = min(1.0, ratio)
    t = np.arange(n_out) / ratio; i0 = np.floor(t).astype(np.int64); fr = t - i0
    y = np.zeros(n_out, np.float64); Z = 8; half = int(math.ceil(Z / fc))
    xp = np.concatenate([np.zeros(half + 1), x.astype(np.float64), np.zeros(half + 2)])
    for j in range(-half, half + 1):
        d = j - fr
        w = np.where(np.abs(d) * fc < Z, np.i0(8.0 * np.sqrt(np.clip(1 - (d * fc / Z) ** 2, 0, 1))) / np.i0(8.0), 0)
        y += xp[i0 + j + half + 1] * fc * np.sinc(d * fc) * w
    return y.astype(np.float32)

def to_22050(m, rate):
    if rate == 44100: return halfband(m)
    if rate == 22050: return m
    return resample_other(m, rate)

# ---------------------------------------------------------------- front end (6.5)
def _logpoly(S):
    t = (S + 1).astype(np.float32); b = t.view(np.uint32); e = ((b >> 23) & 0xff).astype(np.int32) - 127
    f = ((b & np.uint32(0x7fffff)) | np.uint32(0x3f800000)).view(np.float32) - 1
    return ((np.float32(0.40526167) - np.float32(0.10423073) * f) * f + e * np.float32(0.30103)).astype(np.float32)

def logmag_all(x, scale=1.0):
    """Fine frame f analyses samples [32(f+1)-512, 32(f+1)) (ring of 512 = 480 old + 32 new, zeros before the start)."""
    N = 512; hop = 32
    w = (0.5 * (0.5 - 0.5 * np.cos(np.arange(N) * 2 * np.pi / (N - 1)))).astype(np.float32)
    xs = (x * np.float32(scale)).astype(np.float32)
    xp = np.concatenate([np.zeros(N - hop, np.float32), xs])
    nfine = len(x) // hop
    L = np.empty((nfine, 80), np.float32)
    for a in range(0, nfine, 4096):
        fr = np.arange(a, min(nfine, a + 4096))
        idx = (fr * hop)[:, None] + np.arange(N)[None, :]
        S = (np.abs(np.fft.rfft(xp[idx] * w, axis=1)[:, :80]) * 2.0).astype(np.float32)
        L[fr] = _logpoly(S)
    return L

def transients(L, opt):
    nfine = len(L)
    Lz = np.vstack([np.zeros((8, 80), np.float32), L])               # Lz[f+8] = L[f], zeros before frame 0
    fine = np.maximum(0, Lz[8:] - Lz[7:-1]).sum(1)                    # fine flux vs previous fine frame
    bass = L[:, 0] + L[:, 1] + L[:, 2]                                # +0x1d8
    co = opt['coarse_at']
    nco = (nfine - co - 1) // 8 + 1
    fidx = 8 * np.arange(nco) + co
    craw = np.maximum(0, Lz[fidx + 8] - Lz[fidx]).sum(1)              # against 8 fine frames earlier
    coarse = craw.copy(); coarse[1:] = (craw[1:] + craw[:-1]) * 0.5; coarse[0] = craw[0] * 0.5
    nb = min(nco // 43, nfine // 344)
    thr = np.zeros(43 * nb, np.float64)
    for b in range(nb):
        s = slice(43 * b, 43 * b + 43)
        thr[s] = np.maximum(0, coarse[s] - 1.25 * coarse[s].sum() / 43)
    def g(i): return thr[i] if 0 <= i < len(thr) else 0.0
    T = []; W = []; diag = []
    nco_t = len(thr)
    for cen in range(0, nco_t):
        c = thr[cen]
        if c <= 0: continue
        if not all(c > g(cen + k) for k in (-3, -2, -1, 1, 2, 3)): continue
        nc = cen - opt['nc_off']
        b = (nc + 4) // 43                                            # block whose loop sees this centre
        if b >= nb or cen + 3 >= nco_t: continue
        x1, x2, x3 = g(nc - 1), g(nc - 2), g(nc - 3)
        u = 0
        if opt['u_shift']:
            d = x1 - x2; r = max(0.0, c - x1); m = max(d, r); u = 1 if r < d else 0
            if m < x2 - x3: u = 2
        t0 = (nc - 1 - u) * DT
        if opt['snap'] == 'none':
            t = max(0.0, t0)
        else:
            idx = int(math.floor(t0 * 86.1328125 + 0.5)) if t0 >= 0 else -int(math.floor(-t0 * 86.1328125 + 0.5))
            sb = b if opt['snap'] == 'current' else max(0, idx // 43)
            slot = idx % 43; cf = slot * 8
            blk = fine[344 * sb:344 * sb + 344]
            lo = max(0, cf - 12); hi = min(343, cf + 12)
            seg = blk[lo:hi]
            am = cf
            if len(seg) and seg.max() > 0: am = lo + int(np.argmax(seg))   # first strict maximum, running max starts at 0
            t = max(0.0, (am - cf - 3) * 32 * (1 / 22050.0) + idx * DT)
        T.append(t); W.append(c if opt.get('weight', 'c') == 'c' else coarse[cen]); diag.append((cen, u))
    T = np.array(T); W = np.array(W, np.float64)
    if len(W): W = W / W.max()                                        # 0x140f087a0, +0x2c
    # w2 (5.2): sum over +-68 frames of sign(k)*bass[t+k], clipped at 0. AMBIGUOUS: frame grid (fine vs coarse) and the
    # index of t. Here: fine frames, t = round(time/FINE). w2 only picks the beat inside the bar, never the phase in a beat.
    cs = np.concatenate([[0.0], np.cumsum(bass.astype(np.float64))])
    def S(a, b_):                                                     # sum bass[a:b_] clipped to the array
        a = min(max(a, 0), nfine); b_ = min(max(b_, 0), nfine); return cs[b_] - cs[a]
    W2 = np.array([max(0.0, S(tf + 1, tf + 69) - S(tf - 68, tf)) for tf in np.round(T / FINE).astype(int)]) if len(T) else np.array([])
    order = np.argsort(T, kind='stable')
    return T[order], W[order], W2[order]

# ---------------------------------------------------------------- phase (5.4, 6.6)
TAPS = np.array([0.2, 0.4, 0.6, 0.8, 1.0, 0.8, 0.6, 0.4, 0.2])

def fold_hist(T, w, tempo, nb):
    P = 60.0 / tempo
    b = np.floor(np.fmod(T, P) / P * nb).astype(np.int64)
    h = np.zeros(nb)
    for d in range(-4, 5):
        np.add.at(h, (b + d) % nb, w * TAPS[d + 4])
    return h

def refine(T, w, c, halfWidth=1.0):
    levels = int(math.log10(halfWidth)) + 4
    step = halfWidth * 0.1; lower = c - halfWidth; width = 2 * halfWidth
    master = np.zeros(1024); nbins = 128; best = c; trace = []
    for lev in range(levels):
        n = int(round(width / step))
        bestS = -1.0; bestH = None
        for k in range(1, n + 2):                                     # k = 1..n+1, first strict improvement wins
            t = lower + k * width / n
            h = fold_hist(T, w, t, nbins)
            s = ((h.mean() - h) ** 2).sum() / nbins
            if s > bestS: bestS = s; best = t; bestH = h
        shift = int(round(math.log2(1024 // nbins)))
        master += bestH[np.arange(1024) >> shift]
        trace.append((lev + 1, nbins, best, bestS))
        lower = best - step; width = 2 * step; step *= 0.1; nbins *= 2
    result = lower + width                                            # last range's upper edge = best + 0.0001
    return result, best, master, trace, bestH

def centroid(T, w, tempo, phase, mode):
    if mode == 'off': return phase
    Y = 60.0 / tempo
    p = np.fmod(T, Y) / Y - phase / Y
    p = (p + 0.5) % 1.0 - 0.5                                         # wrapped to [-0.5, 0.5)
    wt = (1 - np.minimum(1, np.abs(p) * 64)) ** 2
    if mode == 'tri_w1': wt = wt * w
    if wt.sum() <= 0: return phase
    return phase + (wt * p).sum() / wt.sum() * Y                      # offset in seconds (p * Y)

def bar_phase(T, w, w2, tempo, phase0, cmode):
    Y = 60.0 / tempo
    t0 = centroid(T, w, tempo, phase0, cmode)
    n = len(T)
    b = np.array([w2[i] if 0 < i < n - 1 and w2[i] > w2[i - 1] and w2[i] > w2[i + 1] else 0.0 for i in range(n)])
    env = 0.0; prev = T[0] if n else 0.0
    for i in range(n):                                                # AMBIGUOUS: dt in seconds (taken literally)
        env *= math.exp((T[i] - prev) * -0.02); prev = T[i]
        raw = b[i]; b[i] = max(0.0, b[i] - env); env = max(raw, env)
    if n and b.max() > 0: b = np.where(b == b.max(), b, 0.0)
    sc = []
    for i in range(4):
        cand = t0 + i * Y
        d = np.fmod(T, 4 * Y) - cand
        d = d - 4 * Y * np.ceil((d - 2 * Y) / (4 * Y))               # into (-2Y, 2Y]
        sc.append((b * np.maximum(0, 1 - np.abs(d) / Y) ** 2).sum())
    first = t0 + int(np.argmax(sc)) * Y
    while first < 0: first += 4 * Y
    return centroid(T, w, tempo, first, cmode), t0, sc

def top_peaks(master, Y, k=5):
    n = len(master); pk = [i for i in range(n) if master[i] > master[i - 1] and master[i] >= master[(i + 1) % n]]
    pk.sort(key=lambda i: -master[i])
    return [(round(i / 1024 * Y * 1000, 1), round(master[i] / master.max(), 3)) for i in pk[:k]]

def phase_pipeline(T, w1, w2, c, opt):
    fw = w1 if opt['fold_weight'] == 'w1' else (np.ones_like(w1) if opt['fold_weight'] == 'one' else np.where(w1 >= 0.2, w1, 0))
    tempo, mid, master, trace, lastH = refine(T, fw, c)
    peak = int(np.argmax(master if opt.get('phase_hist', 'master') == 'master' else lastH))
    phase0 = (peak + (0.5 if opt['bin_centre'] else 0.0)) / 1024 * 60.0 / mid
    first, t0, sc = bar_phase(T, w1, w2, tempo, phase0, opt['centroid_w'])
    return dict(tempo=tempo, phase0=phase0, t0=t0, first=first, master=master, trace=trace, barscores=sc)

# ---------------------------------------------------------------- collection and tracks
HALF = ['Will Alonso 2021 Remastered Afro Tribe Mix', 'Jus Livin (Extended', 'Turnt Up (Master Fale Remix)', 'The Player Jam (Original Mix)']
SKIP = ['Moromiwa', 'Soul Makossa', 'uYanginika', 'Semphete', 'Wena', 'Love Life', 'Clap Your Hands', 'Mabyala', 'Movi M',
        'iLizwe', 'Hypnosis', "Comin' 2 Get You", 'Deeper Thoughts']

def read_collection():
    s = open(NML, encoding='utf-8').read(); out = []
    for e in re.findall(r'<ENTRY.*?</ENTRY>', s, re.S):
        m = re.search(r'<LOCATION DIR="([^"]*)" FILE="([^"]*)"', e)
        bpm = re.search(r'<TEMPO BPM="([^"]*)"', e)
        g = re.findall(r'<CUE_V2[^>]*TYPE="4" START="([^"]*)"', e)
        if not (m and bpm and len(g) == 1): continue
        d = html.unescape(m.group(1)).replace('/:', '/'); f = html.unescape(m.group(2))
        if '/Music/' not in d: continue
        p = os.path.join(STAGE, d.split('/Music/', 1)[1], f)
        t = re.search(r'TITLE="([^"]*)"', e)
        out.append(dict(path=p, file=f, title=html.unescape(t.group(1)) if t else f, bpm=float(bpm.group(1)), start_ms=float(g[0])))
    return out

def pick_tracks():
    col = [c for c in read_collection() if os.path.exists(c['path'])]
    half = [next(c for c in col if k in c['title']) for k in HALF]
    ctl = [c for c in col if 110 <= c['bpm'] < 220 and not any(s in c['file'] for s in SKIP) and c not in half]
    ctl.sort(key=lambda c: c['file'].lower())
    mp3 = [c for c in ctl if c['file'].lower().endswith('.mp3')]; oth = [c for c in ctl if not c['file'].lower().endswith('.mp3')]
    sel = [oth[i * len(oth) // 3] for i in range(min(3, len(oth)))]
    sel += [mp3[i * len(mp3) // (20 - len(sel))] for i in range(20 - len(sel))]
    return [dict(c, group='half-beat') for c in half] + [dict(c, group='control') for c in sel]

VARIANTS = [
    ('default (spec as written)', {}),
    ('tempo_src=traktor', dict(tempo_src='traktor')),
    ('coarse_at=8n', dict(coarse_at=0)),
    ('nc_off=1 (centre = nc+1)', dict(nc_off=1)),
    ('no u back-track', dict(u_shift=False)),
    ('snap=own block', dict(snap='own')),
    ('snap=none', dict(snap='none')),
    ('w1 = pre-threshold coarse', dict(weight='raw')),
    ('fold weight = 1', dict(fold_weight='one')),
    ('fold weight w1>=0.2', dict(fold_weight='w1_02')),
    ('phase from last level only', dict(phase_hist='last')),
    ('centroid also x w1', dict(centroid_w='tri_w1')),
    ('centroid off', dict(centroid_w='off')),
    ('phase0 at bin centre', dict(bin_centre=True)),
    ('input x32768', dict(scale=32768.0)),
    ('FFT scaled 1/N (x 1/512)', dict(scale=1 / 512)),
    ('FFT scaled 2/N (x 1/256)', dict(scale=1 / 256)),
    ('FFT 1/N + coarse_at=8n', dict(scale=1 / 512, coarse_at=0)),
]
DETAIL = ['default (spec as written)', 'FFT scaled 1/N (x 1/512)']

def wrap_ms(a, b, bpm):
    Y = 60.0 / bpm; d = (a - b) % Y
    if d > Y / 2: d -= Y
    return d * 1000.0

def run_track(tr):
    m, rate, shift = load_audio(tr['path'])
    x = to_22050(m, rate)
    dur = len(x) / SR
    Lc = {}
    out = dict(file=tr['file'], group=tr['group'], bpm_tk=tr['bpm'], first_tk=tr['start_ms'] / 1000.0, rate=rate, shift=shift, var={})
    tcache = {}
    port_c = None
    for name, ov in VARIANTS:
        opt = dict(DEFAULT, **ov)
        if opt['scale'] not in Lc: Lc.clear(); Lc[opt['scale']] = logmag_all(x, opt['scale'])
        key = (opt['scale'], opt['coarse_at'], opt['nc_off'], opt['u_shift'], opt['snap'], opt['weight'])
        if key not in tcache: tcache[key] = transients(Lc[opt['scale']], opt)
        T, w1, w2 = tcache[key]
        if port_c is None:                                            # 5.3 windowed tempo on the default transients
            ov_t, _, _ = windowrule.detect(list(T), list(w1), dur)
            xx = ov_t
            while xx * 0.5 >= 110.0: xx *= 0.5                         # 5.3 octave step; one candidate for 110..220
            port_c = xx; out['tempo_53'] = ov_t
        c = tr['bpm'] if opt['tempo_src'] == 'traktor' else port_c
        r = phase_pipeline(T, w1, w2, c, opt)
        Y = 60.0 / r['tempo']
        out['var'][name] = dict(tempo=r['tempo'], first=r['first'], t0=r['t0'], phase0=r['phase0'],
                                err_ms=wrap_ms(r['first'], out['first_tk'], tr['bpm']),
                                n=len(T), peaks=top_peaks(r['master'], Y),
                                tk_bin=round(float(r['master'][int((out['first_tk'] % Y) / Y * 1024) % 1024] / r['master'].max()), 3))
    return out

FINDINGS = """## Findings (run of 2026-11-16)

**Score.** Spec as written: 18 of 24 within 3 % of a beat (1 of 4 half-beat cases, 17 of 20 controls). With the FFT magnitude
scaled by 1/N (x 1/512, or any scale at or below about 1/128, i.e. the near-linear part of log10(1 + mag)): **21 of 24**
(Jus Livin and all 20 controls; median |error| 2.6 ms, every match within 1.1 % of a beat). Matches are not marginal: when the port is
right it sits 0.1 to 5 ms from Traktor's marker; when it is wrong it is a half beat (+-0.5 % of the beat) away.

**Choices that matter.**
1. FFT scaling (6.5, "flag 8 = unscaled", medium, open item 6.7.3). The only choice that moves many tracks: unscaled (spec) gets
   controls 7, 9 and 21 a half beat wrong; 1/N fixes all three and breaks none. Unscaled magnitudes put log10(1 + mag) in its
   log regime, which lifts hats and offbeat clicks; 1/N keeps it near linear, so the loud low bins (kicks) dominate the flux, w1 and
   the fold histogram. Recommendation for DEV2: treat the FFT as scaled by 1/N until the library code is read. It costs about 2 ms
   of systematic lateness (the snap lands later on bass-heavy flux); unscaled matches sit at -0.7 ms.
2. Coarse frame alignment (8n+7 vs 8n), the u back-track and the nc offset: they move matched tracks by 0.5 to 2 ms (8n or no u
   gives +0.1 ms, the tightest) and flip single near-tie tracks (Player Jam), nothing systematic.
3. No effect within 3 %: tempo source (5.3 tempo or Traktor's; the 4-level search lands on the same tempo), snap block quirk
   ('current' vs 'own'), centroid weight, phase at bin centre, pre-threshold w1. Turning the snap off costs about 11 ms everywhere.
   w2 and barPhase cannot move the phase inside a beat (all candidates are t0 + iY), so they are not the cause.
4. Fold weight 1 instead of w1 fixes Turnt Up but breaks 4 controls: the weighting matters, w1 as written is right.

**The three half-beat cases the port does not reproduce (Deeper Thoughts, Turnt Up, Player Jam).**
- Turnt Up and Player Jam: Traktor's marker sits exactly on the second peak of the port's fold histogram (Turnt Up 470.8 ms vs peak
  471-473 ms; Player Jam 366.4 vs 363-367 ms), the other side of a half beat from the port's winner. So the tempo, the fold, the
  kernel and the centroid agree with Traktor; only the ranking of the two fold peaks differs. No option tested flips both without
  breaking controls; making the front end more kick-weighted (1/N) moves these two further from Traktor (the port's peak gets
  stronger), so Traktor's marker there is on the weaker-bass side.
- Deeper Thoughts: Traktor's tempo is 125.9903 against the port's 126.0001 (every variant), and its phase (39 ms) is not on any port
  fold peak (bin height 0.26). The 0.0098 BPM difference is 28 ms of drift over the track, so Traktor folded a different transient
  list (or a different 5.3 tempo). This one fails at the transient/tempo stage, before phase.
- Stage responsible: the transient weights (front end, 6.5) or something after the phase that can move by half a beat. Section 5.4
  says nothing after t0 can; the only later stage is module B (5.6, mode 9 only, `first = fmod(first + argmax_phase * step / bpm,
  240 / bpm)`), whose `step` is not given in the spec. If `step` is a half beat, module B would explain exactly this pattern (an
  exact +Y/2 move onto the other fold peak). Next read: 0x140f09de0 / 0x140f051a0 for `step`, and 0x141e60900 flag 8 for the FFT scale.
- Provenance caveat: the Traktor grids of all 24 tracks are dated 2021 to 2025 and are identical in the 3.11.1, 4.0.0 and 4.4.1
  collection copies (233 of 240 entries unchanged since 3.11.1), so they may come from an older analyser than the 4.4.1 binary
  the spec was read from. A fresh Traktor 4.4.1 analysis of the three tracks would separate "port wrong" from "grid older".
"""

def fmt_results(res):
    L = ['# Traktor beat-phase reference port: results', '',
         'Port: `phase_ref.py` (sections 5.2, 5.4, 6.5, 6.6, 7.2 of `analysis-key-beat-gain.md`). Audio: read-only copies in',
         '`C:\\HvCapture\\carbon-music-stage`, decoded by ffmpeg, put on the Traktor timeline (tagged MP3: + delay + 529 + 1152 samples',
         'of silence, grid-sync-verify.md section 2), mono (L+R)/2, half-band 2:1 to 22050 Hz. Traktor: `C:\\HvCapture\\hv101\\collection-carbon-4.4.1.nml`,',
         'AutoGrid (type 4) START and TEMPO BPM. Error = port first beat minus Traktor marker, wrapped to +-half a Traktor beat. Match = |error| <= 3 % of a beat.', '']
    # summary
    L += ['## Variant summary (one change from the spec each)', '', '| variant | half-beat matches (of 4) | control matches (of %d) | all | median abs error, ms |' % sum(r['group'] == 'control' for r in res), '|---|---|---|---|---|']
    for name, _ in VARIANTS:
        hb = ct = 0; errs = []
        for r in res:
            v = r['var'][name]; Y = 60000.0 / r['bpm_tk']; ok = abs(v['err_ms']) <= 0.03 * Y; errs.append(abs(v['err_ms']))
            if ok: hb += r['group'] == 'half-beat'; ct += r['group'] == 'control'
        L.append('| %s | %d | %d | %d | %.1f |' % (name, hb, ct, hb + ct, float(np.median(errs))))
    for dname in DETAIL:
        L += ['', '## Per track: ' + dname, '',
              'n = transients; t0 = phase after the first centroid (s); first = port first beat (s); peaks = top 5 local maxima of the 1024-bin master fold histogram',
              'as phase in ms inside the beat / height relative to the maximum; Traktor bin = master height at Traktor phase / max. 5.3 tempo = windowed-rule tempo (default front end) before the octave fold.', '',
              '| # | group | track | Traktor BPM | 5.3 tempo | port BPM | Traktor first (s) | Traktor phase (ms) | port first (s) | port phase (ms) | t0 (s) | error ms | % beat | n | top 5 peaks | Traktor bin |',
              '|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|']
        for i, r in enumerate(res):
            v = r['var'][dname]; Y = 60000.0 / r['bpm_tk']
            L.append('| %d | %s | %s | %.4f | %.3f | %.4f | %.4f | %.1f | %.4f | %.1f | %.4f | %+.1f | %+.1f | %d | %s | %.3f |' % (
                i + 1, r['group'], r['file'][:60].replace('|', '/'), r['bpm_tk'], r['tempo_53'], v['tempo'], r['first_tk'], (r['first_tk'] * 1000) % Y,
                v['first'], (v['first'] * 1000) % (60000.0 / v['tempo']), v['t0'], v['err_ms'], 100 * v['err_ms'] / Y, v['n'],
                ' '.join('%.0f/%.2f' % p for p in v['peaks']), v['tk_bin']))
    L += ['', '## Per track error (ms) per variant', '', '| # | ' + ' | '.join(n for n, _ in VARIANTS) + ' |', '|---|' + '---|' * len(VARIANTS)]
    for i, r in enumerate(res):
        L.append('| %d | ' % (i + 1) + ' | '.join('%+.1f' % r['var'][n]['err_ms'] for n, _ in VARIANTS) + ' |')
    return '\n'.join(L) + '\n'

if __name__ == '__main__':
    from concurrent.futures import ProcessPoolExecutor
    tracks = pick_tracks()
    if len(sys.argv) > 1: tracks = tracks[:int(sys.argv[1])]
    with ProcessPoolExecutor(max_workers=8) as ex:
        res = list(ex.map(run_track, tracks))
    md = fmt_results(res)
    json.dump(res, open(os.path.join(os.environ.get('PHASE_REF_JSON_DIR', _HERE), 'phase_ref_raw.json'), 'w'), indent=0, default=float) if os.environ.get('PHASE_REF_JSON_DIR') else None
    open(os.path.join(_HERE, 'phase_ref_results.md'), 'w', encoding='utf-8').write(md)
    print(md)
