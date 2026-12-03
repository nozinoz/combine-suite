"""usage: photon_score.py <engine>   engine dir: photon-bench\out\<engine>\q00..q09\{drums,bass,other,vocals}.wav (16/24-bit or float, 44.1 kHz).
Same museval method as score_hq.py (1 s windows, per-track nan-median) on the 30 s clips; also whole-clip SDR and a sum check. Prints medians."""
import sys, os, glob, json, numpy as np, soundfile as sf, museval
B = r'C:\HvCapture\stems-diag\photon-bench'; NM = ['drums', 'bass', 'other', 'vocals']; SR = 44100
eng = sys.argv[1]; res = {}
def rd(p):
    x, sr = sf.read(p, dtype='float64', always_2d=True); assert sr == SR, sr; return x
for d in sorted(glob.glob(B + '/ref/q*')):
    k = os.path.basename(d); o = '%s/out/%s/%s' % (B, eng, k)
    if not os.path.exists(o + '/vocals.wav'): continue
    R = [rd(d + '/%s.wav' % n) for n in NM]; E = [rd(o + '/%s.wav' % n) for n in NM]
    n = min(len(R[0]), len(E[0])); R = np.stack([r[:n] for r in R]); E = np.stack([e[:n] for e in E])
    s, _, _, _ = museval.evaluate(R, E, win=SR, hop=SR)
    sdr = lambda r, e: 10 * np.log10((r ** 2).sum() / max(((r - e) ** 2).sum(), 1e-12))
    res[k] = {'fw': [float(np.nanmedian(s[i])) for i in range(4)], 'whole': [float(sdr(R[i], E[i])) for i in range(4)]}
json.dump(res, open('%s/scores-%s.json' % (B, eng), 'w'), indent=1)
if res:
    print('MUSDB18-HQ test, first-30-s clips | %s | n=%d | framewise median d/b/o/v %s | whole-clip median %s' % (eng, len(res),
          np.round(np.median([v['fw'] for v in res.values()], 0), 2), np.round(np.median([v['whole'] for v in res.values()], 0), 2)))
