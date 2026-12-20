pub mod gpu;
pub mod hwmon;
pub mod linux;
pub mod mock;
pub mod platform;
pub mod power;
pub mod rgb;

use omend_ipc::{
    CapabilityManifest, DoctorReport, FanMode, GpuMuxMode, GpuStatus, LightingConfig,
    PerformanceProfile, PowerConfig, TelemetryFrame,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum HalError {
    #[error("feature not supported on this hardware: {0}")]
    Unsupported(String),
    #[error("hardware I/O error: {0}")]
    Io(String),
    #[error("invalid parameter: {0}")]
    InvalidParam(String),
}

pub type HalResult<T> = Result<T, HalError>;

/// Hardware Abstraction Layer implemented by both `LinuxHardwareBackend` and `MockHardwareBackend`.
pub trait HardwareBackend: Send + Sync {
    fn is_mock(&self) -> bool;

    fn capabilities(&self) -> CapabilityManifest;

    fn doctor_report(&self) -> DoctorReport;

    fn sample_telemetry(&self) -> HalResult<TelemetryFrame>;

    fn get_profile(&self) -> HalResult<PerformanceProfile>;
    fn set_profile(&self, profile: PerformanceProfile) -> HalResult<PerformanceProfile>;

    /// Apply fan control mode & target duty cycles (0..=100).
    fn apply_fan_control(
        &self,
        mode: FanMode,
        cpu_duty_pct: u8,
        gpu_duty_pct: u8,
    ) -> HalResult<()>;

    /// Mandatory safety revert called on daemon shutdown or watchdog trip.
    fn revert_fans_to_auto(&self) -> HalResult<()>;

    fn get_power_config(&self) -> HalResult<PowerConfig>;
    fn set_tdp(&self, pl1_watts: u32, pl2_watts: u32) -> HalResult<PowerConfig>;
    fn set_battery_charge_limit(&self, enabled: bool, limit_pct: u8) -> HalResult<PowerConfig>;

    fn get_gpu_status(&self) -> HalResult<GpuStatus>;
    fn set_gpu_mux_mode(&self, mode: GpuMuxMode) -> HalResult<GpuStatus>;

    fn get_lighting(&self) -> HalResult<LightingConfig>;
    fn set_lighting(&self, cfg: LightingConfig) -> HalResult<LightingConfig>;
}

pub fn create_backend(mock: bool) -> Box<dyn HardwareBackend> {
    if mock {
        Box::new(mock::MockHardwareBackend::new())
    } else {
        Box::new(linux::LinuxHardwareBackend::probe())
    }
}
