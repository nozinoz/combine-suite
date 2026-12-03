"""HV-081: export Meta's HT-Demucs v4 (CAC) to ONNX for Harvesta, without the STFT.

The network part of `HTDemucs.forward` is adapted from Demucs (Meta Platforms, MIT licence):
everything from the normalised spectrogram to the stems' spectrogram and time-branch output.
The STFT before it and the inverse STFT after it are left out of the graph (ONNX has no complex
STFT); Harvesta computes them (app/src/stems.rs), exactly as demucs/spec.py does.

Graph, one segment of the model's training length (7.8 s at 44.1 kHz = 343980 samples):
  inputs   mix  [1, 2, L]        float32, the stereo segment (time branch)
           mag  [1, 4, 2048, T]  float32, the segment's spectrogram as CAC channels
                                  (L real, L imag, R real, R imag), T = ceil(L / 1024)
  outputs  spec [1, S, 4, 2048, T]  each stem's spectrogram, CAC, de-normalised
           wave [1, S, 2, L]        each stem's time-branch output, de-normalised
  stem = istft(spec) + wave

Never commit or ship the .onnx files or the checkpoints: private use only (HV-081, the user's
OK of 9 Nov 2026), and the weights' licence is unclear.

  python export_htdemucs.py <out_dir> [htdemucs|htdemucs_ft] [model index]

htdemucs_ft is a bag of four specialists, one per stem (drums, bass, other, vocals); index 3
alone is the vocal model Traktor 4 also uses next to htdemucs.
"""
import math
import sys
import torch
from einops import rearrange
from demucs.pretrained import get_model


class Core(torch.nn.Module):
    def __init__(self, m):
        super().__init__()
        self.m = m

    def forward(self, mix, mag):
        m = self.m
        x = mag
        B, C, Fq, T = x.shape
        mean = x.mean(dim=(1, 2, 3), keepdim=True)
        std = x.std(dim=(1, 2, 3), keepdim=True)
        x = (x - mean) / (1e-5 + std)
        xt = mix
        meant = xt.mean(dim=(1, 2), keepdim=True)
        stdt = xt.std(dim=(1, 2), keepdim=True)
        xt = (xt - meant) / (1e-5 + stdt)
        saved, saved_t, lengths, lengths_t = [], [], [], []
        for idx, encode in enumerate(m.encoder):
            lengths.append(x.shape[-1])
            inject = None
            if idx < len(m.tencoder):
                lengths_t.append(xt.shape[-1])
                tenc = m.tencoder[idx]
                xt = tenc(xt)
                if not tenc.empty:
                    saved_t.append(xt)
                else:
                    inject = xt
            x = encode(x, inject)
            if idx == 0 and m.freq_emb is not None:
                frs = torch.arange(x.shape[-2], device=x.device)
                emb = m.freq_emb(frs).t()[None, :, :, None].expand_as(x)
                x = x + m.freq_emb_scale * emb
            saved.append(x)
        if m.crosstransformer:
            if m.bottom_channels:
                b, c, f, t = x.shape
                x = rearrange(x, "b c f t-> b c (f t)")
                x = m.channel_upsampler(x)
                x = rearrange(x, "b c (f t)-> b c f t", f=f)
                xt = m.channel_upsampler_t(xt)
            x, xt = m.crosstransformer(x, xt)
            if m.bottom_channels:
                x = rearrange(x, "b c f t-> b c (f t)")
                x = m.channel_downsampler(x)
                x = rearrange(x, "b c (f t)-> b c f t", f=f)
                xt = m.channel_downsampler_t(xt)
        for idx, decode in enumerate(m.decoder):
            skip = saved.pop(-1)
            x, pre = decode(x, skip, lengths.pop(-1))
            offset = m.depth - len(m.tdecoder)
            if idx >= offset:
                tdec = m.tdecoder[idx - offset]
                length_t = lengths_t.pop(-1)
                if tdec.empty:
                    pre = pre[:, :, 0]
                    xt, _ = tdec(pre, None, length_t)
                else:
                    skip = saved_t.pop(-1)
                    xt, _ = tdec(xt, skip, length_t)
        S = len(m.sources)
        x = x.view(B, S, -1, Fq, T)
        x = x * std[:, None] + mean[:, None]
        xt = xt.view(B, S, -1, mix.shape[-1])
        xt = xt * stdt[:, None] + meant[:, None]
        return x, xt


def main():
    # the fused attention kernel PyTorch uses in eval mode has no ONNX form: the plain one
    torch.backends.mha.set_fastpath_enabled(False)
    out = sys.argv[1]
    name = sys.argv[2] if len(sys.argv) > 2 else "htdemucs"
    bag = get_model(name)
    only = int(sys.argv[3]) if len(sys.argv) > 3 else None
    for i, m in enumerate(bag.models):
        if only is not None and i != only:
            continue
        m.eval()
        assert m.cac, "a CAC model is expected"
        L = int(m.segment * m.samplerate)
        T = int(math.ceil(L / m.hop_length))
        mix = torch.randn(1, 2, L)
        mag = torch.randn(1, 4, m.nfft // 2, T)
        path = f"{out}/{name}-{i}.onnx" if len(bag.models) > 1 else f"{out}/{name}.onnx"
        with torch.no_grad():
            torch.onnx.export(Core(m), (mix, mag), path, input_names=["mix", "mag"], output_names=["spec", "wave"], opset_version=17, dynamo=False)
        print(path, "segment", L, "frames", T, "sources", m.sources, "bag weights", [list(map(float, w)) for w in bag.weights][i] if bag.weights else None)


if __name__ == "__main__":
    main()
