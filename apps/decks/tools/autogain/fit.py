"""HV-016: fit a model of Traktor 4.4.1's auto gain on its 37 measured synthetic files.
Model: per block (B ms), weighted power via the measured curve W(f) (interpolated in log f, dB),
block loudness L = 10 log10(power); the track's loudness = the P-th percentile of the block
loudnesses (blocks under -70 dB ignored); gain = offset - loudness."""
import numpy as np, glob, os, re, subprocess
SR = 44100
def read(path):
    out = subprocess.run(['ffmpeg', '-v', 'error', '-i', path, '-f', 'f32le', '-ac', '1', '-ar', str(SR), '-'], capture_output=True, check=True).stdout
    return np.frombuffer(out, dtype=np.float32).astype(np.float64)
truth = {}
for f in [r'C:\HvCapture\autogain\traktor-4.4.1-gain.txt', r'C:\HvCapture\autogain2\traktor-4.4.1-gain.txt']:
    for l in open(f, encoding='utf-8'):
        if l.startswith('#'): continue
        n, pk, pe, an = l.rstrip('\n').split('\t'); truth[(os.path.dirname(f), n)] = float(an)
# the weighting curve from the sines: W(f) = gain(1 kHz) - gain(f)
g1k = truth[(r'C:\HvCapture\autogain2', 'AG2 sine 1000 Hz -12 dB')]
pts = sorted((float(re.search(r'sine ([\d.]+) Hz', n).group(1)), g1k - v) for (d, n), v in truth.items() if 'sine' in n)
pts = [(f, max(w, -60.0)) for f, w in pts]
fx = np.log10([p[0] for p in pts]); wy = np.array([p[1] for p in pts])
def weight_db(freqs):
    lf = np.log10(np.maximum(freqs, 1.0))
    w = np.interp(lf, fx, wy, left=wy[0] + (lf_lo := 0) , right=-60.0)
    # below the lowest point: keep the slope of the last two points
    lo = lf < fx[0]; w[lo] = wy[0] + (lf[lo] - fx[0]) * (wy[1] - wy[0]) / (fx[1] - fx[0])
    return np.maximum(w, -80.0)
files = {}
for (d, n) in truth:
    p = os.path.join(d, n + '.wav'); files[(d, n)] = read(p)
def block_levels(x, B):
    n = int(SR * B / 1000); nb = len(x) // n
    blocks = x[:nb * n].reshape(nb, n) * np.hanning(n)
    spec = np.abs(np.fft.rfft(blocks, axis=1)) ** 2
    w = 10 ** (weight_db(np.fft.rfftfreq(n, 1 / SR)) / 10)
    pw = (spec * w).sum(axis=1) / (np.sum(np.hanning(n) ** 2) * n / 2)
    return 10 * np.log10(np.maximum(pw, 1e-20))
best = None
for B in [50, 75, 100, 125, 150, 200, 300]:
    lv = {k: block_levels(x, B) for k, x in files.items()}
    for P in [x / 2 for x in range(170, 200)]:
        est = {}
        for k, L in lv.items():
            L = L[L > -70]
            est[k] = np.percentile(L, P) if len(L) else -100
        keys = [k for k in truth if '16000' not in k[1]]
        off = np.median([truth[k] + est[k] for k in keys])
        err = np.array([off - est[k] - truth[k] for k in keys])
        score = np.sqrt(np.mean(err ** 2))
        if best is None or score < best[0]:
            best = (score, B, P, off, {k[1]: round(e, 2) for k, e in zip(keys, err)})
print('rms err %.3f dB, block %d ms, percentile %d, offset %.3f' % best[:4])
for n, e in sorted(best[4].items(), key=lambda x: -abs(x[1])): print(f'  {e:+.2f}  {n}')
