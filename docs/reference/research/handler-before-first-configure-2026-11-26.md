# Installing the device error handler BEFORE eframe's first surface configure (desk note, DEV4, 26 Nov; 1.2 only)

**Gap.** `surface_guard::install_handler` runs in eframe's creation closure, which is after egui-wgpu has created the device and done its first `Surface::configure`. An error in that first configure reaches wgpu's default (panicking) handler: the start-up panic the Yoga showed (that one turned out to be session 0). After start-up the handler is ours (int.62).

**Route (checked in egui-wgpu 0.37.0 source, `src/setup.rs`, `src/lib.rs:223-248`; no build run).** `WgpuSetup::CreateNew` only takes a `device_descriptor: Arc<dyn Fn(&Adapter)->DeviceDescriptor>`: it never hands us the device, so no hook there. `WgpuSetup::Existing { instance, adapter, device, queue }` does: we build the four objects ourselves, call `device.on_uncaptured_error(...)` on the device, then pass them in via `options.wgpu_options.wgpu_setup`. The handler is then in place before eframe makes or configures any surface.

**Cost.**
- We take over what `CreateNew` does: instance (DX12 only, flags), adapter choice (power preference, our selector), the device descriptor (limits/features eframe asks for), all `block_on`-ed before `run_native`. About 60-80 lines in `main.rs`/a new `gpu_setup.rs`.
- No `compatible_surface` hint (the window does not exist yet): fine on Windows DX12 (any adapter presents), but the choice of adapter on a hybrid-GPU laptop must be tested on the Yoga and the Carbon, and our "DX12 only" rule kept.
- Risk: a different adapter/limits than today changes every candidate's behaviour on the gig laptop: needs a full pass on the Yoga. So 1.2, not 1.1.
- Gain: closes the last panic path (first configure); today it is one proven case (session 0, no desktop), which already fails differently (no window at all).

**Test (c), the headless bad-config test:** after this change it can run without a window: create instance+device, install the handler, `configure` a surface with a zero-size config, assert no panic. Not written (needs a hidden window on the Mini PC, desk-only, 1.2).
