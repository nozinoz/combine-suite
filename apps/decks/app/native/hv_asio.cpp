// HV-060: two calls of the Steinberg ASIO SDK that asio-sys (cpal's ASIO layer) does not offer:
// the latencies the loaded driver reports, and its own control panel. Built only with the `asio`
// feature (build.rs), from the SDK's own header, so g++ links them to the SDK functions compiled
// into asio-sys's libasio.a. Both act on the driver the SDK has loaded now (none: ASE_NotPresent).

#include "asio.h"

extern "C" long hv_asio_latencies(long *input, long *output) {
    return ASIOGetLatencies(input, output);
}

extern "C" long hv_asio_control_panel(void) {
    return ASIOControlPanel();
}
