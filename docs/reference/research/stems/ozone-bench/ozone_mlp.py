"""Re-implementation sketch of Ozone 12 small stem models (GRU x2 + linear mask). Weights are read from the installed
Ozone files at run time, never copied. Mini PC / numpy only."""
import numpy as np, soundfile as sf, itertools, sys
N, HOP = 2048, 512
WIN = np.hanning(N + 1)[:-1].astype(np.float32)
sig = lambda x: 1 / (1 + np.exp(-x))
def stft(x):  # x (n,) -> (T,1025) complex
    p = np.pad(x, (N // 2, N // 2 + N)); T = 1 + (len(x) + N // 2) // HOP
    idx = np.arange(N)[None, :] + HOP * np.arange(T)[:, None]
    return np.fft.rfft(p[idx] * WIN, axis=1)
def istft(S, n):
    T = S.shape[0]; out = np.zeros(HOP * (T - 1) + N + N); wsum = np.zeros_like(out)
    fr = np.fft.irfft(S, axis=1) * WIN
    for t in range(T):
        out[t * HOP:t * HOP + N] += fr[t]; wsum[t * HOP:t * HOP + N] += WIN ** 2
    out = out / np.maximum(wsum, 1e-8)
    return out[N // 2:N // 2 + n]
def load(name):
    z = np.load(r'C:\Program Files\iZotope\Ozone 12\Resources\%s-small_sanitized.npz' % name)
    return [z['arr_%d' % i].astype(np.float32) for i in range(22)]
def gru_layer(x, groups, h0, roles, reset_first=True, zconv=0):
    r_i, z_i, n_i = roles; g = groups
    pre = [x @ g[k][0] + g[k][2] for k in range(3)]
    h = h0.copy(); out = np.empty((len(x), h.shape[-1]), np.float32)
    for t in range(len(x)):
        r = sig(pre[r_i][t] + h @ g[r_i][1]); z = sig(pre[z_i][t] + h @ g[z_i][1])
        n = np.tanh(pre[n_i][t] + ((r * h) @ g[n_i][1] if reset_first else r * (h @ g[n_i][1])))
        h = ((1 - z) * h + z * n) if zconv == 0 else (z * h + (1 - z) * n)
        out[t] = h[0]
    return out
def run(W, X, roles, rf, zc):
    g1 = [(W[0], W[1], W[2]), (W[3], W[4], W[5]), (W[6], W[7], W[8])]
    g2 = [(W[10], W[11], W[12]), (W[13], W[14], W[15]), (W[16], W[17], W[18])]
    h1 = gru_layer(X, g1, W[9], roles, rf, zc)
    h2 = gru_layer(h1, g2, W[19], roles, rf, zc)
    return h2 @ W[20] + W[21]
