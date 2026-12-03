"""HV-081: check the exported core against Demucs itself, with the STFT done in NumPy the way
Harvesta does it (the reference for app/src/stems.rs).

  python check_onnx.py <model.onnx> [htdemucs]
"""
import sys
import time
import numpy as np
import onnxruntime as ort
import torch
from demucs.pretrained import get_model

NFFT, HOP = 4096, 1024


def window():
    # torch.hann_window(n) is periodic
    return 0.5 - 0.5 * np.cos(2 * np.pi * np.arange(NFFT) / NFFT)


def spec(x):
    """x [C, L] -> CAC [2C, 2048, le]: HTDemucs._spec then _magnitude."""
    C, L = x.shape
    le = int(np.ceil(L / HOP))
    pad = HOP // 2 * 3
    x = np.pad(x, ((0, 0), (pad, pad + le * HOP - L)), mode="reflect")
    # torch.stft center=True pads n_fft // 2 by reflection
    x = np.pad(x, ((0, 0), (NFFT // 2, NFFT // 2)), mode="reflect")
    n = 1 + (x.shape[1] - NFFT) // HOP
    w = window()
    out = np.empty((C, NFFT // 2 + 1, n), dtype=np.complex128)
    for c in range(C):
        frames = np.stack([x[c, i * HOP: i * HOP + NFFT] * w for i in range(n)], axis=1)
        out[c] = np.fft.rfft(frames, axis=0) / np.sqrt(NFFT)
    z = out[:, :-1, 2: 2 + le]
    m = np.empty((2 * C, NFFT // 2, le), dtype=np.float32)
    m[0::2] = z.real
    m[1::2] = z.imag
    return m


def ispec(m, length):
    """CAC [2C, 2048, T] -> [C, length]: HTDemucs._mask (cac) then _ispec."""
    z = m[0::2] + 1j * m[1::2]
    C, Fr, T = z.shape
    z = np.pad(z, ((0, 0), (0, 1), (2, 2)))
    pad = HOP // 2 * 3
    le = HOP * int(np.ceil(length / HOP)) + 2 * pad
    w = window()
    n = z.shape[2]
    full = NFFT + HOP * (n - 1)
    out = np.zeros((C, full))
    norm = np.zeros(full)
    for i in range(n):
        norm[i * HOP: i * HOP + NFFT] += w * w
    for c in range(C):
        frames = np.fft.irfft(z[c], n=NFFT, axis=0) * np.sqrt(NFFT)
        for i in range(n):
            out[c, i * HOP: i * HOP + NFFT] += frames[:, i] * w
    out = out / np.where(norm > 1e-11, norm, 1.0)
    out = out[:, NFFT // 2: NFFT // 2 + le]
    return out[:, pad: pad + length]


def main():
    path = sys.argv[1]
    name = sys.argv[2] if len(sys.argv) > 2 else "htdemucs"
    m = get_model(name).models[0].eval()
    L = int(m.segment * m.samplerate)
    sr = m.samplerate
    t = np.arange(L) / sr
    rng = np.random.default_rng(1)
    # a music-like test: kicks, hats, a bass line, a chord and a voice-like formant tone
    beat = (t * 2.0) % 1.0
    kick = np.sin(2 * np.pi * 55 * t) * np.exp(-beat * 12)
    hat = rng.standard_normal(L) * np.exp(-((t * 4.0) % 1.0) * 40) * 0.3
    bass = 0.4 * np.sign(np.sin(2 * np.pi * 41.2 * t)) * 0.5
    chord = 0.15 * sum(np.sin(2 * np.pi * f * t) for f in (220, 277.2, 329.6))
    voice = 0.2 * np.sin(2 * np.pi * 440 * t + 3 * np.sin(2 * np.pi * 5 * t)) * (np.sin(2 * np.pi * 0.5 * t) > 0)
    mono = kick + hat + bass + chord + voice
    mix = np.stack([mono, 0.9 * mono + 0.05 * rng.standard_normal(L)]).astype(np.float32) * 0.5

    with torch.no_grad():
        ref = m(torch.from_numpy(mix)[None]).numpy()[0]  # [S, 2, L]
    sess = ort.InferenceSession(path, providers=["CPUExecutionProvider"])
    mag = spec(mix.astype(np.float64))[None]
    t0 = time.time()
    s, w = sess.run(None, {"mix": mix[None], "mag": mag})
    took = time.time() - t0
    stems = np.stack([ispec(s[0, k], L) + w[0, k] for k in range(s.shape[1])])
    err = np.abs(stems - ref).max()
    rel = np.sqrt(((stems - ref) ** 2).mean()) / np.sqrt((ref ** 2).mean())
    total = stems.sum(axis=0)
    sum_db = 10 * np.log10((total ** 2).mean() / (mix ** 2).mean())
    resid_db = 10 * np.log10(((total - mix) ** 2).mean() / (mix ** 2).mean())
    print(f"{name}: one 7.8 s segment in {took:.2f} s on ONNX Runtime; vs Demucs: max |diff| {err:.2e}, rms rel {rel:.2e}")
    print(f"stems summed vs the mix: level {sum_db:+.2f} dB, residual {resid_db:.1f} dB")


if __name__ == "__main__":
    main()
