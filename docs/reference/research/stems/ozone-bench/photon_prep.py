"""Builds the Photon bench inputs from MUSDB18-HQ TEST clips only (no songs of the user's). 10 quality clips = first 30 s of every 5th track;
3 speed songs ~150/195/375 s (nearest tracks by length; the longest is two tracks joined). Also writes refs (4 stems, same window) for scoring."""
import glob, os, numpy as np, soundfile as sf
T = r'C:\HvCapture\stems-diag\musdb18hq-test\test'; B = r'C:\HvCapture\stems-diag\photon-bench'
tr = sorted(glob.glob(T + '/*')); NM = ['drums', 'bass', 'other', 'vocals']
def cut(d, a, b, name):
    os.makedirs(B + '/ref/' + name, exist_ok=True)
    for n in NM + ['mixture']:
        x, sr = sf.read(d + '/%s.wav' % n, dtype='float32', always_2d=True); x = x[a * sr:b * sr]
        sf.write((B + '/in/%s.wav' % name) if n == 'mixture' else (B + '/ref/%s/%s.wav' % (name, n)), x, sr, subtype='PCM_16' if n == 'mixture' else 'FLOAT')
for i, d in enumerate(tr[::5][:10]): cut(d, 30, 60, 'q%02d' % i)
dur = {os.path.basename(d): sf.info(d + '/mixture.wav').duration for d in tr}
for tgt, nm in ((150, 'speed_2m30'), (195, 'speed_3m15')):
    k = min(dur, key=lambda k: abs(dur[k] - tgt)); x, sr = sf.read(T + '/%s/mixture.wav' % k, dtype='float32', always_2d=True); sf.write(B + '/in/%s.wav' % nm, x, sr, subtype='PCM_16'); print(nm, k, dur[k])
ks = sorted(dur, key=lambda k: -dur[k])[:2]; x = np.concatenate([sf.read(T + '/%s/mixture.wav' % k, dtype='float32', always_2d=True)[0] for k in ks])[:375 * 44100]
sf.write(B + '/in/speed_6m15.wav', x, 44100, subtype='PCM_16'); print('speed_6m15', ks, len(x) / 44100)
