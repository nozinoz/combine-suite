//! CLAP, VST3 (adapter), and DevKit plugin boundary contracts (Stage 5/8).
//!
//! Pure contract types only — no host FFI, OS, or dynamic-loading dependencies.

/// Supported plugin/block formats across the engine boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PluginFormat {
    /// Native CLAP block (in-process via clack-host for first-party blocks).
    Clap,
    /// Third-party VST3 hosted via out-of-process adapter.
    Vst3Adapter,
    /// Combine DevKit custom block.
    DevKit,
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
}
