//! Composable `AdapterRegistry` that layers generic OS adapters, vendor adapters,
//! optional extensions (e.g. OpenRGB), or `--mock` mode.

use std::sync::Arc;

use lomen_protocol::{
    CapabilityManifest, DoctorReport, FanConfig, GpuMuxMode, GpuStatus, LightingConfig,
    PerformanceProfile, PowerConfig, TelemetryFrame, PROTOCOL_VERSION,
};

use crate::core::hal::{HalError, HalResult, HardwareAdapter};

pub struct AdapterRegistry {
    mock_mode: bool,
    adapters: Vec<Arc<dyn HardwareAdapter>>,
}

impl AdapterRegistry {
    pub fn new(mock_mode: bool) -> Self {
        Self { mock_mode, adapters: Vec::new() }
    }

    /// Register an adapter if its `probe()` succeeds, keeping adapters sorted
    /// from highest priority (`Mock` / `Extension` / `Vendor`) to lowest (`GenericOs`).
    pub fn register(&mut self, adapter: Arc<dyn HardwareAdapter>) {
        if !adapter.probe() {
            return;
        }
        self.adapters.push(adapter);
        self.adapters.sort_by(|a, b| b.layer().cmp(&a.layer()));
    }

    pub fn is_mock(&self) -> bool {
        self.mock_mode
    }

    pub fn active_adapter_names(&self) -> Vec<String> {
        self.adapters.iter().map(|a| a.name().to_string()).collect()
    }

    /// Merge capabilities across all registered adapters.
    pub fn capabilities(&self) -> CapabilityManifest {
        let mut merged = CapabilityManifest {
            mock_mode: self.mock_mode,
            os: std::env::consts::OS.to_string(),
            active_adapters: self.active_adapter_names(),
            supported_profiles: Vec::new(),
            fan_rpm_read: false,
            fan_manual_control: false,
            fan_curve_control: false,
            cpu_tdp_control: false,
            cpu_tdp_min_w: 0,
            cpu_tdp_max_w: 0,
            gpu_telemetry: false,
            gpu_mux_modes: Vec::new(),
            battery_charge_limit: false,
            rgb_zones: 0,
            rgb_effects: Vec::new(),
            game_profiles: true,
        };

        for adapter in &self.adapters {
            let cap = adapter.capabilities();
            for p in cap.supported_profiles {
                if !merged.supported_profiles.contains(&p) {
                    merged.supported_profiles.push(p);
                }
            }
            merged.fan_rpm_read |= cap.fan_rpm_read;
            merged.fan_manual_control |= cap.fan_manual_control;
            merged.fan_curve_control |= cap.fan_curve_control;
            if cap.cpu_tdp_control {
                merged.cpu_tdp_control = true;
                if merged.cpu_tdp_min_w == 0 || cap.cpu_tdp_min_w < merged.cpu_tdp_min_w {
                    merged.cpu_tdp_min_w = cap.cpu_tdp_min_w;
                }
                if cap.cpu_tdp_max_w > merged.cpu_tdp_max_w {
                    merged.cpu_tdp_max_w = cap.cpu_tdp_max_w;
                }
            }
            merged.gpu_telemetry |= cap.gpu_telemetry;
            for m in cap.gpu_mux_modes {
                if !merged.gpu_mux_modes.contains(&m) {
                    merged.gpu_mux_modes.push(m);
                }
            }
            merged.battery_charge_limit |= cap.battery_charge_limit;
            if cap.rgb_zones > merged.rgb_zones {
                merged.rgb_zones = cap.rgb_zones;
            }
            for e in cap.rgb_effects {
                if !merged.rgb_effects.contains(&e) {
                    merged.rgb_effects.push(e);
                }
            }
            merged.game_profiles |= cap.game_profiles;
        }

        merged
    }

    fn dispatch<T, F>(&self, op: &str, f: F) -> HalResult<T>
    where
        F: Fn(&dyn HardwareAdapter) -> HalResult<T>,
    {
        for adapter in &self.adapters {
            match f(adapter.as_ref()) {
                Ok(val) => return Ok(val),
                Err(HalError::Unsupported(_)) => continue,
                Err(e) => return Err(e),
            }
        }
        Err(HalError::Unsupported(format!("no active adapter supports {op}")))
    }

    pub fn read_telemetry(&self) -> HalResult<TelemetryFrame> {
        self.dispatch("read_telemetry", |a| a.read_telemetry())
    }

    pub fn set_profile(&self, profile: PerformanceProfile) -> HalResult<()> {
        self.dispatch("set_profile", |a| a.set_profile(profile))
    }

    pub fn set_fan_config(&self, config: &FanConfig) -> HalResult<()> {
        self.dispatch("set_fan_config", |a| a.set_fan_config(config))
    }

    pub fn revert_fans_auto(&self) -> HalResult<()> {
        // Attempt revert on all adapters that support it; succeed if at least one succeeds.
        let mut any_ok = false;
        let mut last_err = None;
        for adapter in &self.adapters {
            match adapter.revert_fans_auto() {
                Ok(()) => any_ok = true,
                Err(HalError::Unsupported(_)) => {}
                Err(e) => last_err = Some(e),
            }
        }
        if any_ok {
            Ok(())
        } else if let Some(e) = last_err {
            Err(e)
        } else {
            Err(HalError::Unsupported("no active adapter supports fan auto revert".into()))
        }
    }

    pub fn set_cpu_tdp(&self, pl1_watts: u32, pl2_watts: Option<u32>) -> HalResult<PowerConfig> {
        self.dispatch("set_cpu_tdp", |a| a.set_cpu_tdp(pl1_watts, pl2_watts))
    }

    pub fn get_power_config(&self) -> HalResult<PowerConfig> {
        self.dispatch("get_power_config", |a| a.get_power_config())
    }

    pub fn set_battery_limit(&self, enabled: bool, limit_pct: u8) -> HalResult<PowerConfig> {
        self.dispatch("set_battery_limit", |a| a.set_battery_limit(enabled, limit_pct))
    }

    pub fn get_gpu_status(&self) -> HalResult<GpuStatus> {
        self.dispatch("get_gpu_status", |a| a.get_gpu_status())
    }

    pub fn set_gpu_mux(&self, mode: GpuMuxMode) -> HalResult<GpuStatus> {
        self.dispatch("set_gpu_mux", |a| a.set_gpu_mux(mode))
    }

    pub fn set_rgb(&self, config: &LightingConfig) -> HalResult<()> {
        self.dispatch("set_rgb", |a| a.set_rgb(config))
    }

    pub fn get_rgb(&self) -> HalResult<LightingConfig> {
        self.dispatch("get_rgb", |a| a.get_rgb())
    }

    pub fn doctor_report(&self, daemon_version: &str, warnings: Vec<String>) -> DoctorReport {
        let (board_vendor, board_name, product_name) = self
            .adapters
            .iter()
            .find_map(|a| a.board_info())
            .unwrap_or_else(|| ("Unknown".into(), "Unknown".into(), "Unknown".into()));

        let kernel_or_build = read_kernel_or_build();

        DoctorReport {
            daemon_version: daemon_version.to_string(),
            protocol_version: PROTOCOL_VERSION.to_string(),
            os: std::env::consts::OS.to_string(),
            kernel_or_build,
            board_vendor,
            board_name,
            product_name,
            active_adapters: self.active_adapter_names(),
            capabilities: self.capabilities(),
            warnings,
        }
    }
}

fn read_kernel_or_build() -> String {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "linux-unknown".into())
    }
    #[cfg(not(target_os = "linux"))]
    {
        format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
    }
}
