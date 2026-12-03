"""HV-016: a second set of synthetic auto-gain test files (Traktor's weighting curve and gating).
20 s, 44.1 kHz, 16-bit stereo (both channels the same), levels as RMS per channel, no clipping."""
import numpy as np, os
SR = 44100; N = SR * 20
OUT = r'C:\HvCapture\autogain2'
rng = np.random.default_rng(16)
def wav(name, x):
    assert np.max(np.abs(x)) < 1.0, name
    pcm = np.repeat((x * 32767).round().astype('<i2')[:, None], 2, axis=1).tobytes()
    hdr = b'RIFF' + (36 + len(pcm)).to_bytes(4, 'little') + b'WAVEfmt ' + (16).to_bytes(4, 'little') + (1).to_bytes(2, 'little') + (2).to_bytes(2, 'little') + SR.to_bytes(4, 'little') + (SR * 4).to_bytes(4, 'little') + (4).to_bytes(2, 'little') + (16).to_bytes(2, 'little') + b'data' + len(pcm).to_bytes(4, 'little')
    open(os.path.join(OUT, name + '.wav'), 'wb').write(hdr + pcm)
def at(x, db):
    return x / np.sqrt(np.mean(x ** 2)) * 10 ** (db / 20)
def pink(n):
    f = np.fft.rfftfreq(n, 1 / SR); s = rng.standard_normal(len(f)) + 1j * rng.standard_normal(len(f))
    s[1:] /= np.sqrt(f[1:]); s[0] = 0
    return np.fft.irfft(s, n)
t = np.arange(N) / SR
for hz in [31.5, 40, 50, 63, 80, 100, 125, 160, 250, 400, 630, 1000, 1600, 2500, 4000, 6300, 10000, 12500, 16000]:
    wav(f'AG2 sine {hz:g} Hz -12 dB', at(np.sin(2 * np.pi * hz * t), -12))
p = pink(N)
for db in [-30, -36]:
    wav(f'AG2 pink {db} dB', at(p, db))
def parts(fracs):  # [(fraction of the file, dB)]
    x = np.zeros(N); i = 0
    for k, (fr, db) in enumerate(fracs):
        m = int(N * fr) if k < len(fracs) - 1 else N - i
        x[i:i + m] = at(p[i:i + m], db) if db is not None else 0
        i += m
    return x
wav('AG2 gate 50pc -18 50pc -30', parts([(0.5, -18), (0.5, -30)]))
wav('AG2 gate 25pc -18 75pc -30', parts([(0.25, -18), (0.75, -30)]))
wav('AG2 gate 10pc -18 90pc -30', parts([(0.1, -18), (0.9, -30)]))
wav('AG2 gate 5pc -18 95pc -30', parts([(0.05, -18), (0.95, -30)]))
wav('AG2 gate 50pc silence 50pc -18', parts([(0.5, None), (0.5, -18)]))
print(len(os.listdir(OUT)), 'files')
