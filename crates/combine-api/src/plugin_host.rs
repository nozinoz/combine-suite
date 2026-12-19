//! CLAP, VST3 (adapter), and DevKit plugin boundary contracts (Stage 5/8).
//!
//! Pure contract types only — no host FFI, OS, or dynamic-loading dependencies.

/// Supported plugin/block formats across the engine boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PluginFormat {
    /// Native CLAP block (in-process via clack-host for first-party blocks).
    Clap,
    /// Third-party CLAP plugin hosted via out-of-process crash-isolated worker.
    ClapAdapter,
    /// Third-party VST3 hosted via out-of-process adapter.
    Vst3Adapter,
    /// Combine DevKit custom block.
    DevKit,
}

impl PluginFormat {
    /// Returns true if this format is permitted to run in-process on the audio thread.
    #[inline]
    pub const fn default_in_process(self) -> bool {
        matches!(self, Self::Clap | Self::DevKit)
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Clap => "CLAP (in-process)",
            Self::ClapAdapter => "CLAP (worker)",
            Self::Vst3Adapter => "VST3 (worker)",
            Self::DevKit => "DevKit (in-process)",
        }
    }
}

/// Stable identifier for a plugin/block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PluginId(pub u64);

/// Stable parameter identifier within a plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParameterId(pub u32);

/// Normalized parameter value (`0.0..=1.0`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ParameterValue(pub f32);

/// Descriptor for a plugin/block registered with the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginDescriptor {
    pub id: PluginId,
    pub format: PluginFormat,
    pub latency_samples: u32,
    pub in_process: bool,
}

/// Errors across the plugin host boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginBoundaryError {
    NotFound,
    UnsupportedFormat,
    OutOfProcessCrashed,
    InvalidParameter,
    LoadFailed,
    GuiUnavailable,
    InvalidBounds,
}

/// Platform window handle API used for embedded external plugin GUIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NativeWindowApi {
    #[default]
    Win32Hwnd,
    CocoaNsView,
    X11Window,
    WaylandSurface,
}

/// Opaque native parent/child window handle passed across the plugin GUI boundary
/// (e.g. a Win32 `HWND` cast to `usize`) without importing OS-specific FFI types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct NativeWindowHandle {
    pub api: NativeWindowApi,
    pub raw_id: usize,
}

impl NativeWindowHandle {
    pub const NULL_WIN32: Self = Self {
        api: NativeWindowApi::Win32Hwnd,
        raw_id: 0,
    };

    #[inline]
    pub const fn from_win32_hwnd(hwnd: usize) -> Self {
        Self {
            api: NativeWindowApi::Win32Hwnd,
            raw_id: hwnd,
        }
    }

    #[inline]
    pub const fn as_win32_hwnd(self) -> Option<usize> {
        match self.api {
            NativeWindowApi::Win32Hwnd if self.raw_id != 0 => Some(self.raw_id),
            _ => None,
        }
    }

    #[inline]
    pub const fn is_null(self) -> bool {
        self.raw_id == 0
    }
}

/// Embedding mode for an external native plugin GUI window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PluginGuiMode {
    #[default]
    Embedded,
    Floating,
}

/// Lifecycle state of a hosted plugin's native editor window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PluginGuiState {
    #[default]
    Closed,
    Opening,
    Open,
    Hidden,
    Crashed,
}

/// Physical-pixel bounds and DPI scale for a plugin GUI window (`HWND` child rect).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PluginGuiBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub dpi_scale: f32,
}

impl Default for PluginGuiBounds {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
            dpi_scale: 1.0,
        }
    }
}

impl PluginGuiBounds {
    #[inline]
    pub const fn new(x: i32, y: i32, width: u32, height: u32, dpi_scale: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
            dpi_scale,
        }
    }

    #[inline]
    pub fn is_valid(&self) -> bool {
        self.width > 0 && self.height > 0 && self.dpi_scale.is_finite() && self.dpi_scale > 0.0
    }

    /// Clamp bounds to the plugin's declared [`PluginGuiSizeHints`].
    pub fn clamp_to_hints(self, hints: PluginGuiSizeHints) -> Self {
        let min_w = hints.min_width.max(1);
        let min_h = hints.min_height.max(1);
        let max_w = if hints.max_width == 0 {
            u32::MAX
        } else {
            hints.max_width.max(min_w)
        };
        let max_h = if hints.max_height == 0 {
            u32::MAX
        } else {
            hints.max_height.max(min_h)
        };
        let mut w = self.width.clamp(min_w, max_w);
        let mut h = self.height.clamp(min_h, max_h);
        if let Some(ar) = hints.aspect_ratio {
            if ar.is_finite() && ar > 0.0 {
                h = ((w as f32) / ar).round().clamp(min_h as f32, max_h as f32) as u32;
                w = ((h as f32) * ar).round().clamp(min_w as f32, max_w as f32) as u32;
            }
        }
        Self {
            x: self.x,
            y: self.y,
            width: w,
            height: h,
            dpi_scale: if self.dpi_scale.is_finite() && self.dpi_scale > 0.0 {
                self.dpi_scale
            } else {
                1.0
            },
        }
    }
}

/// Resize constraints advertised by a native CLAP/VST3 plugin GUI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PluginGuiSizeHints {
    pub can_resize: bool,
    pub min_width: u32,
    pub min_height: u32,
    /// `0` indicates unbounded maximum width.
    pub max_width: u32,
    /// `0` indicates unbounded maximum height.
    pub max_height: u32,
    /// Optional locked width/height aspect ratio.
    pub aspect_ratio: Option<f32>,
}

impl Default for PluginGuiSizeHints {
    fn default() -> Self {
        Self {
            can_resize: true,
            min_width: 240,
            min_height: 160,
            max_width: 0,
            max_height: 0,
            aspect_ratio: None,
        }
    }
}

/// Descriptor snapshot of an active or closed plugin editor window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PluginGuiDescriptor {
    pub plugin_id: PluginId,
    pub mode: PluginGuiMode,
    pub state: PluginGuiState,
    pub parent: NativeWindowHandle,
    pub child: NativeWindowHandle,
    pub bounds: PluginGuiBounds,
    pub hints: PluginGuiSizeHints,
}

/// Host-side callbacks invoked when a plugin initiates GUI resize/show/hide/close.
pub trait PluginGuiHostFrame: Send {
    fn request_resize(&mut self, plugin_id: PluginId, requested: PluginGuiBounds) -> bool;
    fn request_show(&mut self, plugin_id: PluginId);
    fn request_hide(&mut self, plugin_id: PluginId);
    fn on_closed(&mut self, plugin_id: PluginId, by_crash: bool);
}

/// Lifecycle contract for opening, embedding, resizing, hiding, and closing an
/// external native plugin GUI window (`HWND` / `NSView` / `X11`).
pub trait PluginGuiLifecycle {
    fn plugin_id(&self) -> PluginId;
    fn gui_state(&self) -> PluginGuiState;
    fn gui_descriptor(&self) -> PluginGuiDescriptor;
    fn size_hints(&self) -> Result<PluginGuiSizeHints, PluginBoundaryError>;

    /// Open and parent the plugin editor inside `parent` (`HWND`) at `bounds`.
    fn open_embedded(
        &mut self,
        parent: NativeWindowHandle,
        bounds: PluginGuiBounds,
    ) -> Result<PluginGuiBounds, PluginBoundaryError>;

    /// Open the plugin editor as a floating window at `bounds` with suggested `title`.
    fn open_floating(
        &mut self,
        title: &str,
        bounds: PluginGuiBounds,
    ) -> Result<PluginGuiBounds, PluginBoundaryError>;

    /// Resize/reposition the open plugin editor window (physical pixels + DPI scale).
    fn resize(&mut self, bounds: PluginGuiBounds) -> Result<PluginGuiBounds, PluginBoundaryError>;

    /// Update the GUI DPI scale factor without recreating the window.
    fn set_dpi_scale(&mut self, dpi_scale: f32) -> Result<(), PluginBoundaryError>;

    fn show(&mut self) -> Result<(), PluginBoundaryError>;
    fn hide(&mut self) -> Result<(), PluginBoundaryError>;
    fn close(&mut self) -> Result<(), PluginBoundaryError>;
}

/// Lock-free single-producer/single-consumer ring buffer telemetry snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RtRingStats {
    /// Total ring capacity in frames or messages.
    pub capacity: u32,
    /// Currently readable items in the ring.
    pub available_read: u32,
    /// Remaining free slots in the ring.
    pub available_write: u32,
    /// High-water fill ratio observed (`0.0..=1.0`).
    pub peak_fill_ratio: f32,
    /// Cumulative consumer underruns (empty reads when data was expected).
    pub underrun_count: u64,
    /// Cumulative producer overruns (drops when ring was full).
    pub overrun_count: u64,
    /// Total frames/items pushed into the ring.
    pub total_pushed: u64,
    /// Total frames/items popped from the ring.
    pub total_popped: u64,
}

impl RtRingStats {
    #[inline]
    pub const fn new(capacity: u32) -> Self {
        Self {
            capacity,
            available_read: 0,
            available_write: capacity,
            peak_fill_ratio: 0.0,
            underrun_count: 0,
            overrun_count: 0,
            total_pushed: 0,
            total_popped: 0,
        }
    }

    #[inline]
    pub fn fill_ratio(&self) -> f32 {
        if self.capacity == 0 {
            0.0
        } else {
            (self.available_read as f32 / self.capacity as f32).clamp(0.0, 1.0)
        }
    }

    #[inline]
    pub fn is_healthy(&self) -> bool {
        self.underrun_count == 0 && self.overrun_count == 0
    }

    /// Update occupancy counters and peak high-water mark from live ring read/write counts.
    #[inline]
    pub fn update_occupancy(&mut self, available_read: u32, available_write: u32) {
        self.available_read = available_read;
        self.available_write = available_write;
        let ratio = self.fill_ratio();
        if ratio > self.peak_fill_ratio {
            self.peak_fill_ratio = ratio;
        }
    }
}

/// Real-time ring & callback telemetry for a hosted plugin slot or worker bridge.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PluginHostRtMetrics {
    pub plugin_id: Option<PluginId>,
    pub in_process: bool,
    pub latency_samples: u32,
    pub input_ring: RtRingStats,
    pub output_ring: RtRingStats,
    pub param_ring: RtRingStats,
    pub callback_overloads: u64,
    pub avg_callback_us: f32,
    pub max_callback_us: f32,
    pub ipc_roundtrip_us: f32,
    pub bypassed_due_to_crash: bool,
}

/// Read-only inspection trait for RT ring and audio callback health metrics.
pub trait RtRingStatsProvider {
    fn rt_ring_stats(&self) -> PluginHostRtMetrics;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_hwnd_handle_and_bounds_clamping() {
        let null_h = NativeWindowHandle::NULL_WIN32;
        assert!(null_h.is_null());
        assert_eq!(null_h.as_win32_hwnd(), None);

        let hwnd = NativeWindowHandle::from_win32_hwnd(0x0012_3456);
        assert!(!hwnd.is_null());
        assert_eq!(hwnd.as_win32_hwnd(), Some(0x0012_3456));

        let hints = PluginGuiSizeHints {
            can_resize: true,
            min_width: 320,
            min_height: 240,
            max_width: 1280,
            max_height: 720,
            aspect_ratio: Some(4.0 / 3.0),
        };
        let clamped = PluginGuiBounds::new(10, 20, 100, 100, 1.5).clamp_to_hints(hints);
        assert_eq!(clamped.width, 320);
        assert_eq!(clamped.height, 240);
        assert_eq!(clamped.dpi_scale, 1.5);
        assert!(clamped.is_valid());
    }

    #[test]
    fn rt_ring_stats_tracks_occupancy_and_health() {
        let mut stats = RtRingStats::new(1024);
        assert!(stats.is_healthy());
        assert_eq!(stats.fill_ratio(), 0.0);

        stats.update_occupancy(512, 512);
        assert!((stats.fill_ratio() - 0.5).abs() < 1e-6);
        assert!((stats.peak_fill_ratio - 0.5).abs() < 1e-6);

        stats.update_occupancy(128, 896);
        assert!((stats.fill_ratio() - 0.125).abs() < 1e-6);
        assert!((stats.peak_fill_ratio - 0.5).abs() < 1e-6);

        stats.underrun_count = 1;
        assert!(!stats.is_healthy());
    }
}
