import sys, itertools, numpy as np, soundfile as sf
sys.path.insert(0, '.')
from ozone_mlp import *
T = r'C:\HvCapture\stems-diag\musdb18hq-test\test\AM Contra - Heart Peripheral'
sr0 = 44100; a, b = 20 * sr0, 32 * sr0
mix = sf.read(T + '/mixture.wav', dtype='float32')[0][a:b].T; voc = sf.read(T + '/vocals.wav', dtype='float32')[0][a:b].T
def sdr(ref, est): return 10 * np.log10((ref ** 2).sum() / max(((ref - est) ** 2).sum(), 1e-12))
print('mixture-as-estimate SDR %.2f' % sdr(voc, mix))
S = [stft(mix[c]) for c in range(2)]
W = load('vocals')
feats = {'mag': lambda m: m, 'log1p': np.log1p, 'logeps': lambda m: np.log(m + 1e-5), 'sqrt': np.sqrt}
res = []
for fname, ff in feats.items():
    X = np.concatenate([ff(np.abs(S[0])), ff(np.abs(S[1]))], 1).astype(np.float32)
    for roles in itertools.permutations(range(3)):
        for rf in (True, False):
            for zc in (0, 1):
                o = run(W, X, roles, rf, zc); m = sig(o)
                est = np.stack([istft(S[c] * m[:, c * 1025:(c + 1) * 1025], mix.shape[1]) for c in range(2)])
                res.append((sdr(voc, est), fname, roles, rf, zc, float(m.mean())))
res.sort(reverse=True)
for r in res[:10]: print('%.2f %s roles=%s reset_first=%s zconv=%d meanmask %.3f' % r)
print('worst', res[-1])
