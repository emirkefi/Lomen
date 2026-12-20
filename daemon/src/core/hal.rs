//! Hardware Abstraction Layer (HAL) trait and error types for Lomen adapters.

use lomen_protocol::{
    CapabilityManifest, FanConfig, GpuMuxMode, GpuStatus, LightingConfig, PerformanceProfile,
    PowerConfig, TelemetryFrame,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum HalError {
    #[error("unsupported hardware feature: {0}")]
    Unsupported(String),

    #[error("hardware I/O error: {0}")]
    Hardware(String),

    #[error("invalid parameter: {0}")]
    InvalidParam(String),
}

pub type HalResult<T> = Result<T, HalError>;

/// Layer priority for composing adapters in `AdapterRegistry`.
/// Higher values take precedence when resolving controls and telemetry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AdapterLayer {
    GenericOs = 10,
    Vendor = 20,
    Extension = 30,
    Mock = 100,
}

/// Unified hardware adapter interface implemented by OS-generic, vendor-specific,
/// extension (e.g. OpenRGB), and mock backends.
pub trait HardwareAdapter: Send + Sync {
    /// Human-readable adapter identifier (e.g. `"linux-hp-omen"`, `"mock-physics"`).
    fn name(&self) -> &'static str;

    /// Composition priority layer.
    fn layer(&self) -> AdapterLayer {
        AdapterLayer::Vendor
    }

    /// Returns `true` if this adapter detected compatible hardware on the host.
    fn probe(&self) -> bool {
        true
    }

    /// Advertised hardware capabilities for this adapter.
    fn capabilities(&self) -> CapabilityManifest;

    /// Read a live telemetry snapshot.
    fn read_telemetry(&self) -> HalResult<TelemetryFrame> {
        Err(HalError::Unsupported(format!("{} does not provide telemetry", self.name())))
    }

    /// Apply a system performance profile.
    fn set_profile(&self, _profile: PerformanceProfile) -> HalResult<()> {
        Err(HalError::Unsupported(format!("{} does not support performance profiles", self.name())))
    }

    /// Apply fan mode / manual duty / custom curve configuration.
    fn set_fan_config(&self, _config: &FanConfig) -> HalResult<()> {
        Err(HalError::Unsupported(format!("{} does not support fan control", self.name())))
    }

    /// Immediately revert fans to safe BIOS/Auto control (watchdog & shutdown hook).
    fn revert_fans_auto(&self) -> HalResult<()> {
        Err(HalError::Unsupported(format!("{} does not support fan auto revert", self.name())))
    }

    /// Configure CPU power limits (PL1 / PL2 in watts).
    fn set_cpu_tdp(&self, _pl1_watts: u32, _pl2_watts: Option<u32>) -> HalResult<PowerConfig> {
        Err(HalError::Unsupported(format!("{} does not support CPU TDP control", self.name())))
    }

    /// Read current power & battery limit configuration.
    fn get_power_config(&self) -> HalResult<PowerConfig> {
        Err(HalError::Unsupported(format!("{} does not provide power config", self.name())))
    }

    /// Configure battery charge threshold limit.
    fn set_battery_limit(&self, _enabled: bool, _limit_pct: u8) -> HalResult<PowerConfig> {
        Err(HalError::Unsupported(format!(
            "{} does not support battery charge limit",
            self.name()
        )))
    }

    /// Read current GPU and MUX status.
    fn get_gpu_status(&self) -> HalResult<GpuStatus> {
        Err(HalError::Unsupported(format!("{} does not provide GPU status", self.name())))
    }

    /// Switch GPU MUX mode.
    fn set_gpu_mux(&self, _mode: GpuMuxMode) -> HalResult<GpuStatus> {
        Err(HalError::Unsupported(format!("{} does not support GPU MUX switching", self.name())))
    }

    /// Apply RGB lighting configuration.
    fn set_rgb(&self, _config: &LightingConfig) -> HalResult<()> {
        Err(HalError::Unsupported(format!("{} does not support RGB control", self.name())))
    }

    /// Read current RGB lighting configuration.
    fn get_rgb(&self) -> HalResult<LightingConfig> {
        Err(HalError::Unsupported(format!("{} does not provide RGB config", self.name())))
    }

    /// Optional DMI/SMBIOS board metadata `(vendor, board_name, product_name)`.
    fn board_info(&self) -> Option<(String, String, String)> {
        None
    }
}
