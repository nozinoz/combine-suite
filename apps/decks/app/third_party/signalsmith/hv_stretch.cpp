// A small C interface to Signalsmith Stretch (MIT, see LICENSE-signalsmith-stretch.txt), for the
// key lock in stretch.rs. Everything that allocates (the constructor, reset) is called off the
// audio thread; hv_stretch_process() does not allocate (the tests count it, see hv_alloc_*).
//
// Compiled by build.rs with the C++14 flags below. Interleaved stereo float in and out.

#include <cstddef>
#include <cstdlib>
#include <new>
#include <atomic>

#include "signalsmith-stretch.h"

#if defined(_WIN32)
#include <windows.h>
static inline unsigned long hv_this_thread() { return (unsigned long)GetCurrentThreadId(); }
#else
static inline unsigned long hv_this_thread() { return 0; }
#endif

// ---- allocation counting for the tests ------------------------------------------------------
// Every C++ allocation made on the watched thread is counted, because Rust's counting allocator
// does not see them. The replaced operators only add a thread-id check to malloc/free.
static std::atomic<unsigned long> g_watch(0);
static std::atomic<unsigned long long> g_count(0);

static inline void hv_note() {
    unsigned long w = g_watch.load(std::memory_order_relaxed);
    if (w != 0 && w == hv_this_thread()) g_count.fetch_add(1, std::memory_order_relaxed);
}

void *operator new(std::size_t n) {
    hv_note();
    void *p = std::malloc(n ? n : 1);
    if (!p) throw std::bad_alloc();
    return p;
}
void *operator new[](std::size_t n) {
    hv_note();
    void *p = std::malloc(n ? n : 1);
    if (!p) throw std::bad_alloc();
    return p;
}
void operator delete(void *p) noexcept { hv_note(); std::free(p); }
void operator delete[](void *p) noexcept { hv_note(); std::free(p); }
void operator delete(void *p, std::size_t) noexcept { hv_note(); std::free(p); }
void operator delete[](void *p, std::size_t) noexcept { hv_note(); std::free(p); }

extern "C" {

void hv_alloc_watch(unsigned long thread_id) {
    g_count.store(0);
    g_watch.store(thread_id);
}
unsigned long long hv_alloc_count(void) { return g_count.load(); }
unsigned long hv_current_thread(void) { return hv_this_thread(); }

struct hv_stretch {
    signalsmith::stretch::SignalsmithStretch<float> s;
    int ch;
    explicit hv_stretch(long seed) : s(seed) {}
};

struct InView {
    const float *p;
    int ch;
    struct C {
        const float *p;
        int c, ch;
        float operator[](std::size_t i) const { return p[i * ch + c]; }
    };
    C operator[](std::size_t c) const { return C{p, (int)c, ch}; }
};
struct OutView {
    float *p;
    int ch;
    struct C {
        float *p;
        int c, ch;
        float &operator[](std::size_t i) { return p[i * ch + c]; }
    };
    C operator[](std::size_t c) const { return C{p, (int)c, ch}; }
};

hv_stretch *hv_stretch_new(int channels, int block, int interval, int split) {
    hv_stretch *h = new hv_stretch(12345);
    h->ch = channels;
    h->s.configure(channels, block, interval, split != 0);
    return h;
}
void hv_stretch_free(hv_stretch *h) { delete h; }
void hv_stretch_reset(hv_stretch *h) { h->s.reset(); }
int hv_stretch_input_latency(hv_stretch *h) { return h->s.inputLatency(); }
int hv_stretch_output_latency(hv_stretch *h) { return h->s.outputLatency(); }
int hv_stretch_block(hv_stretch *h) { return h->s.blockSamples(); }
int hv_stretch_interval(hv_stretch *h) { return h->s.intervalSamples(); }
void hv_stretch_set_transpose(hv_stretch *h, float factor) { h->s.setTransposeFactor(factor); }

void hv_stretch_seek(hv_stretch *h, const float *in, int frames, double rate) {
    InView v{in, h->ch};
    h->s.seek(v, frames, rate);
}
void hv_stretch_process(hv_stretch *h, const float *in, int in_frames, float *out, int out_frames) {
    InView iv{in, h->ch};
    OutView ov{out, h->ch};
    h->s.process(iv, in_frames, ov, out_frames);
}

}  // extern "C"
