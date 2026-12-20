use std::sync::Mutex;
use std::time::Instant;

use chrono::Utc;
use omend_ipc::{
    CapabilityManifest, DoctorReport, FanMode, GpuMuxMode, GpuStatus, HwmonNodeInfo,
    LightingConfig, PerformanceProfile, PowerConfig, TelemetryFrame, WatchdogState,
    IPC_PROTOCOL_VERSION,
};

use super::{HalError, HalResult, HardwareBackend};

struct MockState {
    started_at: Instant,
    tick: u64,
    profile: PerformanceProfile,
    fan_mode: FanMode,
    target_cpu_duty: u8,
    target_gpu_duty: u8,
    current_cpu_duty: f32,
    current_gpu_duty: f32,
    cpu_temp_c: f32,
    gpu_temp_c: f32,
    power: PowerConfig,
    gpu: GpuStatus,
    lighting: LightingConfig,
}

/// Physics-driven mock simulator for safe development & UI animation testing on any machine.
pub struct MockHardwareBackend {
    state: Mutex<MockState>,
}

impl MockHardwareBackend {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(MockState {
                started_at: Instant::now(),
                tick: 0,
                profile: PerformanceProfile::Balanced,
                fan_mode: FanMode::Auto,
                target_cpu_duty: 45,
                target_gpu_duty: 42,
                current_cpu_duty: 45.0,
                current_gpu_duty: 42.0,
                cpu_temp_c: 56.0,
                gpu_temp_c: 51.0,
                power: PowerConfig {
                    cpu_pl1_watts: 55,
                    cpu_pl2_watts: 90,
                    min_watts: 15,
                    max_watts: 115,
                    battery_charge_limit_enabled: true,
                    battery_charge_limit_pct: 80,
                    backend: "mock-rapl".to_string(),
                },
                gpu: GpuStatus {
                    name: "NVIDIA GeForce RTX 4070 Laptop GPU (Simulated)".to_string(),
                    driver: "565.77 (mock)".to_string(),
                    current_mode: GpuMuxMode::Hybrid,
                    pending_mode: None,
                    reboot_required: false,
                    mux_backend: "mock-supergfxctl".to_string(),
                    supported_modes: vec![
                        GpuMuxMode::Hybrid,
                        GpuMuxMode::Dedicated,
                        GpuMuxMode::Integrated,
                    ],
                },
                lighting: LightingConfig::default(),
            }),
        }
    }
}

impl HardwareBackend for MockHardwareBackend {
    fn is_mock(&self) -> bool {
        true
    }

    fn capabilities(&self) -> CapabilityManifest {
        CapabilityManifest {
            mock_mode: true,
            platform_profile: true,
            fan_rpm_read: true,
            fan_manual_control: true,
            fan_curve_control: true,
            cpu_tdp_control: true,
            gpu_telemetry: true,
            gpu_mux_switch: true,
            battery_charge_limit: true,
            keyboard_rgb: true,
            keyboard_rgb_zones: 4,
            omen_key_listener: true,
        }
    }

    fn doctor_report(&self) -> DoctorReport {
        DoctorReport {
            daemon_version: env!("CARGO_PKG_VERSION").to_string(),
            protocol_version: IPC_PROTOCOL_VERSION.to_string(),
            mock_mode: true,
            board_vendor: "HP (Mock Simulator)".to_string(),
            board_name: "8C78".to_string(),
            product_name: "OMEN Transcend Gaming Laptop 16-u1xxx [MOCK]".to_string(),
            kernel_version: "6.12.10-arch1-1 (mock)".to_string(),
            hp_wmi_loaded: true,
            power_profiles_daemon_active: false,
            platform_profile_path: Some("/sys/firmware/acpi/platform_profile [mock]".to_string()),
            available_platform_profiles: vec![
                "low-power".to_string(),
                "balanced".to_string(),
                "performance".to_string(),
            ],
            hwmon_nodes: vec![
                HwmonNodeInfo {
                    path: "/sys/class/hwmon/hwmon3".to_string(),
                    name: "hp".to_string(),
                    sensors: vec![
                        "fan1_input".into(),
                        "fan2_input".into(),
                        "pwm1".into(),
                        "pwm1_enable".into(),
                    ],
                },
                HwmonNodeInfo {
                    path: "/sys/class/hwmon/hwmon4".to_string(),
                    name: "coretemp".to_string(),
                    sensors: vec!["temp1_input".into(), "temp2_input".into()],
                },
            ],
            rapl_path: Some("/sys/class/powercap/intel-rapl:0 [mock]".to_string()),
            gpu_backend: "nvidia-smi + supergfxctl [mock]".to_string(),
            rgb_backend: "hp-wmi 4-zone RGB [mock]".to_string(),
            omen_key_device: Some("/dev/input/event14 (HP WMI hotkeys) [mock]".to_string()),
            capabilities: self.capabilities(),
            warnings: vec![
                "Running in --mock mode: hardware writes are simulated and no sysfs/WMI registers are touched.".to_string(),
            ],
        }
    }

    fn sample_telemetry(&self) -> HalResult<TelemetryFrame> {
        let mut s = self.state.lock().unwrap();
        s.tick = s.tick.wrapping_add(1);
        let t = s.started_at.elapsed().as_secs_f32();

        // Smooth organic workload wave + profile scaling
        let wave_a = (t * 0.35).sin() * 0.5 + 0.5;
        let wave_b = (t * 0.17 + 1.4).cos() * 0.5 + 0.5;

        let (base_cpu_load, base_gpu_load, profile_watt_mult, base_cpu_mhz, base_gpu_mhz) =
            match s.profile {
                PerformanceProfile::Eco => (18.0, 8.0, 0.52, 2400, 960),
                PerformanceProfile::Balanced => (42.0, 38.0, 0.80, 3850, 1740),
                PerformanceProfile::Performance => (74.0, 78.0, 1.08, 4950, 2380),
            };

        let cpu_load = (base_cpu_load + wave_a * 22.0 + wave_b * 8.0).clamp(4.0, 99.0);
        let gpu_load = (base_gpu_load + wave_b * 18.0).clamp(2.0, 99.0);

        let pl1_cap = s.power.cpu_pl1_watts as f32;
        let cpu_power = ((cpu_load / 100.0) * pl1_cap * profile_watt_mult + 9.0)
            .clamp(7.0, s.power.cpu_pl2_watts as f32);
        let gpu_power = ((gpu_load / 100.0) * 115.0 * profile_watt_mult + 8.0).clamp(6.0, 140.0);

        // Determine target fan duty in Auto/Max/Manual/Curve modes
        let (desired_cpu_duty, desired_gpu_duty) = match s.fan_mode {
            FanMode::Auto => (
                ((s.cpu_temp_c - 32.0) * 1.45).clamp(20.0, 92.0),
                ((s.gpu_temp_c - 32.0) * 1.40).clamp(18.0, 90.0),
            ),
            FanMode::Max => (100.0, 100.0),
            FanMode::Manual | FanMode::Curve => {
                (s.target_cpu_duty as f32, s.target_gpu_duty as f32)
            }
        };

        // Smooth fan ramp inertia
        s.current_cpu_duty += (desired_cpu_duty - s.current_cpu_duty) * 0.28;
        s.current_gpu_duty += (desired_gpu_duty - s.current_gpu_duty) * 0.28;

        // Thermal equilibrium model: heat input minus fan cooling
        let ambient = 29.0;
        let eq_cpu_temp = ambient + cpu_power * 0.78 - s.current_cpu_duty * 0.24;
        let eq_gpu_temp = ambient + gpu_power * 0.56 - s.current_gpu_duty * 0.22;

        s.cpu_temp_c += (eq_cpu_temp.clamp(34.0, 98.0) - s.cpu_temp_c) * 0.22;
        s.gpu_temp_c += (eq_gpu_temp.clamp(32.0, 93.0) - s.gpu_temp_c) * 0.22;

        let fan_cpu_rpm = (s.current_cpu_duty * 58.0).round() as u32;
        let fan_gpu_rpm = (s.current_gpu_duty * 56.0).round() as u32;

        let cpu_freq_mhz = (base_cpu_mhz as f32 + wave_a * 420.0).round() as u32;
        let gpu_clock_mhz = (base_gpu_mhz as f32 + wave_b * 210.0).round() as u32;
        let vram_used = (1400.0 + (gpu_load / 100.0) * 5200.0).round() as u32;

        let battery_pct = if s.power.battery_charge_limit_enabled {
            s.power.battery_charge_limit_pct
        } else {
            98
        };

        Ok(TelemetryFrame {
            timestamp: Utc::now(),
            cpu_temp_c: (s.cpu_temp_c * 10.0).round() / 10.0,
            cpu_load_pct: (cpu_load * 10.0).round() / 10.0,
            cpu_power_w: (cpu_power * 10.0).round() / 10.0,
            cpu_freq_mhz,
            gpu_temp_c: (s.gpu_temp_c * 10.0).round() / 10.0,
            gpu_load_pct: (gpu_load * 10.0).round() / 10.0,
            gpu_power_w: (gpu_power * 10.0).round() / 10.0,
            gpu_clock_mhz,
            gpu_vram_used_mb: vram_used,
            gpu_vram_total_mb: 8192,
            fan_cpu_rpm,
            fan_gpu_rpm,
            fan_cpu_duty_pct: s.current_cpu_duty.round().clamp(0.0, 100.0) as u8,
            fan_gpu_duty_pct: s.current_gpu_duty.round().clamp(0.0, 100.0) as u8,
            system_power_w: ((cpu_power + gpu_power + 16.5) * 10.0).round() / 10.0,
            battery_pct,
            ac_connected: true,
            profile: s.profile,
            fan_mode: s.fan_mode,
            watchdog: WatchdogState::Healthy,
        })
    }

    fn get_profile(&self) -> HalResult<PerformanceProfile> {
        Ok(self.state.lock().unwrap().profile)
    }

    fn set_profile(&self, profile: PerformanceProfile) -> HalResult<PerformanceProfile> {
        let mut s = self.state.lock().unwrap();
        s.profile = profile;
        Ok(s.profile)
    }

    fn apply_fan_control(
        &self,
        mode: FanMode,
        cpu_duty_pct: u8,
        gpu_duty_pct: u8,
    ) -> HalResult<()> {
        let mut s = self.state.lock().unwrap();
        s.fan_mode = mode;
        s.target_cpu_duty = cpu_duty_pct.min(100);
        s.target_gpu_duty = gpu_duty_pct.min(100);
        Ok(())
    }

    fn revert_fans_to_auto(&self) -> HalResult<()> {
        let mut s = self.state.lock().unwrap();
        s.fan_mode = FanMode::Auto;
        Ok(())
    }

    fn get_power_config(&self) -> HalResult<PowerConfig> {
        Ok(self.state.lock().unwrap().power.clone())
    }

    fn set_tdp(&self, pl1_watts: u32, pl2_watts: u32) -> HalResult<PowerConfig> {
        let mut s = self.state.lock().unwrap();
        if pl1_watts < s.power.min_watts || pl2_watts > s.power.max_watts || pl1_watts > pl2_watts {
            return Err(HalError::InvalidParam(format!(
                "TDP out of bounds (min={}W, max={}W, require PL1 <= PL2)",
                s.power.min_watts, s.power.max_watts
            )));
        }
        s.power.cpu_pl1_watts = pl1_watts;
        s.power.cpu_pl2_watts = pl2_watts;
        Ok(s.power.clone())
    }

    fn set_battery_charge_limit(&self, enabled: bool, limit_pct: u8) -> HalResult<PowerConfig> {
        let mut s = self.state.lock().unwrap();
        s.power.battery_charge_limit_enabled = enabled;
        s.power.battery_charge_limit_pct = limit_pct.clamp(60, 100);
        Ok(s.power.clone())
    }

    fn get_gpu_status(&self) -> HalResult<GpuStatus> {
        Ok(self.state.lock().unwrap().gpu.clone())
    }

    fn set_gpu_mux_mode(&self, mode: GpuMuxMode) -> HalResult<GpuStatus> {
        let mut s = self.state.lock().unwrap();
        if s.gpu.current_mode == mode {
            s.gpu.pending_mode = None;
            s.gpu.reboot_required = false;
        } else {
            s.gpu.pending_mode = Some(mode);
            s.gpu.reboot_required = true;
        }
        Ok(s.gpu.clone())
    }

    fn get_lighting(&self) -> HalResult<LightingConfig> {
        Ok(self.state.lock().unwrap().lighting.clone())
    }

    fn set_lighting(&self, cfg: LightingConfig) -> HalResult<LightingConfig> {
        let mut s = self.state.lock().unwrap();
        s.lighting = cfg.clone();
        Ok(cfg)
    }
}
