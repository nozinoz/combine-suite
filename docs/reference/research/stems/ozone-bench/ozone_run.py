"""Ozone-small (GRU x2) separation of MUSDB18-HQ test through numpy; resumable, time budget. usage: ozone_run.py <budget_min> [clip_check]
Writes out\hq\ref\ozone-small\<track>\{drums,bass,other,vocals}.wav and appends timing to ozone-timing.csv. Weights read from the installed Ozone 12 at run time."""
import os, sys, glob, time, numpy as np, soundfile as sf
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ozone_mlp import *
TEST = r'C:\HvCapture\stems-diag\musdb18hq-test\test'; OUT = r'C:\HvCapture\stems-diag\out\hq\ref\ozone-small'
ROLES, RF, ZC = (1, 0, 2), False, 0
Ws = {k: load(k) for k in ('drums', 'bass', 'vocals')}
def sdr(ref, est): return 10 * np.log10((ref ** 2).sum() / max(((ref - est) ** 2).sum(), 1e-12))
def separate(mix):
    S = [stft(mix[c]) for c in range(2)]
    X = np.concatenate([np.abs(S[0]), np.abs(S[1])], 1).astype(np.float32)
    res = {}; t = {}
    for k, W in Ws.items():
        t0 = time.time(); m = sig(np.clip(run(W, X, ROLES, RF, ZC), -30, 30)); t[k] = time.time() - t0
        res[k] = np.stack([istft(S[c] * m[:, c * 1025:(c + 1) * 1025], mix.shape[1]) for c in range(2)])
    res['other'] = mix - res['drums'] - res['bass'] - res['vocals']
    return res, t
budget = float(sys.argv[1]) * 60; t00 = time.time()
if len(sys.argv) > 2:
    d = sorted(glob.glob(TEST + '/*'))[0]; a, b = 20 * 44100, 32 * 44100
    mix = sf.read(d + '/mixture.wav', dtype='float32')[0][a:b].T; r, t = separate(mix)
    for k in ('drums', 'bass', 'vocals'):
        print(k, 'SDR %.2f' % sdr(sf.read(d + '/%s.wav' % k, dtype='float32')[0][a:b].T, r[k]), 'sec %.1f for 12 s' % t[k])
    sys.exit()
for d in sorted(glob.glob(TEST + '/*')):
    k = os.path.basename(d); o = os.path.join(OUT, k)
    if os.path.exists(o + '/vocals.wav'): continue
    if time.time() - t00 > budget: print('budget used'); break
    mix, sr = sf.read(d + '/mixture.wav', dtype='float32'); mix = mix.T; assert sr == 44100
    t0 = time.time(); r, t = separate(mix); tot = time.time() - t0
    os.makedirs(o, exist_ok=True)
    for n in ('drums', 'bass', 'other'): sf.write(o + '/%s.wav' % n, r[n].T, sr, subtype='FLOAT')
    sf.write(o + '/vocals.wav', r['vocals'].T, sr, subtype='FLOAT')
    open(os.path.join(os.path.dirname(OUT), 'ozone-timing.csv'), 'a').write('%s,%.1f,%.1f,%.1f,%.1f,%.1f\n' % (k, mix.shape[1] / sr, tot, t['drums'], t['bass'], t['vocals']))
    print(k, 'song %.0f s, %.0f s for 3 models' % (mix.shape[1] / sr, tot), flush=True)
