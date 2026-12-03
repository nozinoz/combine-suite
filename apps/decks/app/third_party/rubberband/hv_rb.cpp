// A small C interface to Rubber Band (R3 engine, real-time mode; GPL, see VENDORED.md) for the
// key lock engine switch (HV-103). The key lock gives it `in_frames` frames of interleaved stereo
// and wants exactly `out_frames` back: Rubber Band's own output comes in bursts, so a FIFO sits
// between. A reserve of output is held back after a start so a burst never runs short; the extra
// delay is part of the latency stretch.rs measures when it makes the engine.
// Nothing here allocates after hv_rb_new (the buffers are sized for the biggest call).

#include <cstddef>
#include <cstring>
#include <algorithm>
#include <vector>

#include "rubberband/RubberBandStretcher.h"

using RubberBand::RubberBandStretcher;

namespace {
constexpr int MAXCH = 2;
constexpr int CHUNK = 1024;          // frames handed to Rubber Band at a time
constexpr int FIFO = 1 << 15;        // output frames kept (power of two)
constexpr int RESERVE = 768;         // output frames held back after a start
}

struct hv_rb {
    RubberBandStretcher *rb;
    int ch;
    std::vector<float> in[MAXCH];    // CHUNK frames each, deinterleaved
    std::vector<float> tmp[MAXCH];   // retrieval buffers
    std::vector<float> fifo;         // interleaved FIFO
    size_t rd, wr;                   // frames read / written (monotonic)
    bool primed;
    unsigned long long underruns;
    unsigned long long overflows;
    hv_rb(int sr, int channels) : ch(channels), rd(0), wr(0), primed(false), underruns(0), overflows(0) {
        int opts = RubberBandStretcher::OptionProcessRealTime | RubberBandStretcher::OptionEngineFiner |
                   RubberBandStretcher::OptionThreadingNever | RubberBandStretcher::OptionChannelsTogether;
        rb = new RubberBandStretcher((size_t)sr, (size_t)channels, opts, 1.0, 1.0);
        rb->setMaxProcessSize(CHUNK);
        for (int c = 0; c < MAXCH; ++c) { in[c].assign(CHUNK, 0.f); tmp[c].assign(4096, 0.f); }
        fifo.assign((size_t)FIFO * 2, 0.f);
    }
    ~hv_rb() { delete rb; }

    size_t fill() const { return wr - rd; }

    // everything Rubber Band has ready goes to the FIFO
    void drain() {
        for (;;) {
            int avail = rb->available();
            if (avail <= 0) break;
            int n = std::min(avail, 4096);
            float *outp[MAXCH] = { tmp[0].data(), tmp[1].data() };
            size_t got = rb->retrieve(outp, (size_t)n);
            for (size_t i = 0; i < got; ++i) {
                if (fill() >= (size_t)FIFO) { overflows++; rd++; }  // never in a well-fed run
                size_t k = (wr & (FIFO - 1)) * 2;
                fifo[k] = tmp[0][i];
                fifo[k + 1] = ch > 1 ? tmp[1][i] : tmp[0][i];
                wr++;
            }
            if (got == 0) break;
        }
    }

    void feed(const float *src, int frames, double ratio) {
        rb->setTimeRatio(ratio);
        int done = 0;
        while (done < frames) {
            int n = std::min(CHUNK, frames - done);
            for (int i = 0; i < n; ++i) {
                in[0][i] = src[2 * (done + i)];
                in[1][i] = ch > 1 ? src[2 * (done + i) + 1] : src[2 * (done + i)];
            }
            const float *ip[MAXCH] = { in[0].data(), in[1].data() };
            rb->process(ip, (size_t)n, false);
            drain();
            done += n;
        }
    }
};

extern "C" {

hv_rb *hv_rb_new(int sr, int channels) { return new hv_rb(sr, channels); }
void hv_rb_free(hv_rb *h) { delete h; }
void hv_rb_reset(hv_rb *h) {
    h->rb->reset();
    h->rd = h->wr = 0;
    h->primed = false;
}
// R3 takes a different path (and its phases jump) when the scale is exactly 1, so a key lock gliding
// through 1 would click once: keep it a hair off (0.0001 is under a fifth of a cent).
void hv_rb_set_pitch(hv_rb *h, float factor) {
    double f = (double)factor;
    if (f > 0.9999 && f < 1.0001) f = 1.0001;
    h->rb->setPitchScale(f);
}
unsigned long long hv_rb_underruns(hv_rb *h) { return h->underruns; }
unsigned long long hv_rb_overflows(hv_rb *h) { return h->overflows; }

// History for a start: run it through at ratio 1 and throw the output away.
void hv_rb_prefill(hv_rb *h, const float *in, int frames) {
    h->feed(in, frames, 1.0);
    h->rd = h->wr;
    h->primed = false;
}

// Feed `in_frames` and return exactly `out_frames` (zeros while the reserve fills, and on a short fifo).
void hv_rb_process(hv_rb *h, const float *in, int in_frames, float *out, int out_frames) {
    if (in_frames > 0 && out_frames > 0) h->feed(in, in_frames, (double)out_frames / (double)in_frames);
    else if (in_frames > 0) h->feed(in, in_frames, 1e-3);
    if (!h->primed && h->fill() >= (size_t)(RESERVE + out_frames)) h->primed = true;
    for (int i = 0; i < out_frames; ++i) {
        if (h->primed && h->fill() > 0) {
            size_t k = (h->rd & (FIFO - 1)) * 2;
            out[2 * i] = h->fifo[k];
            out[2 * i + 1] = h->fifo[k + 1];
            h->rd++;
        } else {
            out[2 * i] = out[2 * i + 1] = 0.f;
            if (h->primed) h->underruns++;
        }
    }
}

}  // extern "C"
