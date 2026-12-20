//! Physics-driven mock hardware adapter (`--mock`) for safe development and UI testing.

use std::sync::Mutex;
use std::time::Instant;

use chrono::Utc;
use lomen_protocol::{
    BottleneckFlag, CapabilityManifest, FanConfig, FanMode, GpuMuxMode, GpuStatus, LightingConfig,
    PerformanceProfile, PowerConfig, RgbEffect, TelemetryFrame, WatchdogState,
};

use crate::core::hal::{AdapterLayer, HalError, HalResult, HardwareAdapter};

struct MockState {
    started_at: Instant,
    tick: u64,
    profile: PerformanceProfile,
    fan_config: FanConfig,
    current_cpu_duty: f32,
    current_gpu_duty: f32,
    cpu_temp_c: f32,
    gpu_temp_c: f32,
    power: PowerConfig,
    gpu: GpuStatus,
    lighting: LightingConfig,
}

/// Physics-driven simulator producing live CPU/GPU temps, fan RPMs, wattage,
/// `BottleneckFlag`s (`THERMAL_THROTTLE`, `POWER_LIMIT`), and full `CapabilityManifest`.
pub struct MockAdapter {
    state: Mutex<MockState>,
}

impl MockAdapter {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(MockState {
                started_at: Instant::now(),
                tick: 0,
                profile: PerformanceProfile::Balanced,
                fan_config: FanConfig::default(),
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
                    mux_backend: "mock-mux".to_string(),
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

impl Default for MockAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl HardwareAdapter for MockAdapter {
    fn name(&self) -> &'static str {
        "mock-physics"
    }

    fn layer(&self) -> AdapterLayer {
        AdapterLayer::Mock
    }

    fn probe(&self) -> bool {
        true
    }

    fn capabilities(&self) -> CapabilityManifest {
        CapabilityManifest {
            mock_mode: true,
            os: std::env::consts::OS.to_string(),
            active_adapters: vec![self.name().to_string()],
            supported_profiles: vec![
                PerformanceProfile::Eco,
                PerformanceProfile::Balanced,
                PerformanceProfile::Performance,
            ],
            fan_rpm_read: true,
            fan_manual_control: true,
            fan_curve_control: true,
            cpu_tdp_control: true,
            cpu_tdp_min_w: 15,
            cpu_tdp_max_w: 115,
            gpu_telemetry: true,
            gpu_mux_modes: vec![
                GpuMuxMode::Hybrid,
                GpuMuxMode::Dedicated,
                GpuMuxMode::Integrated,
            ],
            battery_charge_limit: true,
            rgb_zones: 4,
            rgb_effects: vec![
                RgbEffect::Static,
                RgbEffect::Breathing,
                RgbEffect::Wave,
                RgbEffect::Off,
            ],
            game_profiles: true,
        }
    }

    fn read_telemetry(&self) -> HalResult<TelemetryFrame> {
        let mut s = self.state.lock().unwrap();
        s.tick += 1;
        let t = s.started_at.elapsed().as_secs_f32();

        // Smooth synthetic workload waves
        let wave_a = (t * 0.45).sin() * 0.5 + 0.5;
        let wave_b = (t * 0.21 + 1.3).cos() * 0.5 + 0.5;

        let (base_cpu_load, base_gpu_load, profile_power_scale) = match s.profile {
            PerformanceProfile::Eco => (18.0, 10.0, 0.55_f32),
            PerformanceProfile::Balanced => (42.0, 48.0, 0.85_f32),
            PerformanceProfile::Performance => (74.0, 86.0, 1.15_f32),
        };

        let cpu_load_pct = (base_cpu_load + wave_a * 24.0).clamp(5.0, 100.0);
        let gpu_load_pct = (base_gpu_load + wave_b * 18.0).clamp(2.0, 100.0);

        let raw_cpu_power = (12.0 + cpu_load_pct * 0.72) * profile_power_scale;
        let pl1_limit = s.power.cpu_pl1_watts as f32;
        let cpu_power_w = raw_cpu_power.min(pl1_limit);
        let power_limited = raw_cpu_power >= pl1_limit * 0.98;

        let gpu_power_w = (10.0 + gpu_load_pct * 1.05) * profile_power_scale;

        // Target fan duty based on active fan mode
        let (target_cpu_duty, target_gpu_duty) = match s.fan_config.mode {
            FanMode::Auto => {
                let c = ((s.cpu_temp_c - 38.0) * 1.45).clamp(22.0, 100.0);
                let g = ((s.gpu_temp_c - 38.0) * 1.45).clamp(20.0, 100.0);
                (c, g)
            }
            FanMode::Max => (100.0, 100.0),
            FanMode::Manual => (
                s.fan_config.manual_cpu_pct.min(100) as f32,
                s.fan_config.manual_gpu_pct.min(100) as f32,
            ),
            FanMode::Curve => (
                s.fan_config.cpu_curve.evaluate(s.cpu_temp_c) as f32,
                s.fan_config.gpu_curve.evaluate(s.gpu_temp_c) as f32,
            ),
        };

        // Smooth fan ramp inertia
        s.current_cpu_duty += (target_cpu_duty - s.current_cpu_duty) * 0.35;
        s.current_gpu_duty += (target_gpu_duty - s.current_gpu_duty) * 0.35;

        // Thermal equilibrium + inertia
        let ambient = 28.0_f32;
        let cpu_eq = ambient + cpu_power_w * 0.92 - s.current_cpu_duty * 0.34;
        let gpu_eq = ambient + gpu_power_w * 0.62 - s.current_gpu_duty * 0.32;
        s.cpu_temp_c = (s.cpu_temp_c + (cpu_eq - s.cpu_temp_c) * 0.25).clamp(32.0, 99.0);
        s.gpu_temp_c = (s.gpu_temp_c + (gpu_eq - s.gpu_temp_c) * 0.25).clamp(30.0, 93.0);

        let fan_cpu_duty_pct = s.current_cpu_duty.round().clamp(0.0, 100.0) as u8;
        let fan_gpu_duty_pct = s.current_gpu_duty.round().clamp(0.0, 100.0) as u8;
        let fan_cpu_rpm = (fan_cpu_duty_pct as u32) * 58;
        let fan_gpu_rpm = (fan_gpu_duty_pct as u32) * 56;

        let cpu_freq_mhz = (1800.0 + cpu_load_pct * 31.0 * profile_power_scale.min(1.05))
            .clamp(1200.0, 5200.0) as u32;
        let gpu_clock_mhz = (600.0 + gpu_load_pct * 19.5).clamp(300.0, 2610.0) as u32;
        let gpu_vram_total_mb = 8192;
        let gpu_vram_used_mb =
            (950.0 + gpu_load_pct * 62.0).clamp(512.0, gpu_vram_total_mb as f32) as u32;

        let mut bottlenecks = Vec::new();
        if s.cpu_temp_c >= 90.0 || s.gpu_temp_c >= 86.0 {
            bottlenecks.push(BottleneckFlag::ThermalThrottle);
        }
        if power_limited {
            bottlenecks.push(BottleneckFlag::PowerLimit);
        }
        if gpu_vram_used_mb >= 7600 {
            bottlenecks.push(BottleneckFlag::VramLimit);
        }
        if (s.cpu_temp_c > 80.0 && fan_cpu_rpm < 500) || (s.gpu_temp_c > 80.0 && fan_gpu_rpm < 500)
        {
            bottlenecks.push(BottleneckFlag::FanStall);
        }

        let battery_pct = if s.power.battery_charge_limit_enabled {
            s.power.battery_charge_limit_pct
        } else {
            98
        };

        Ok(TelemetryFrame {
            timestamp: Utc::now(),
            cpu_temp_c: round1(s.cpu_temp_c),
            cpu_load_pct: round1(cpu_load_pct),
            cpu_power_w: round1(cpu_power_w),
            cpu_freq_mhz,
            gpu_temp_c: round1(s.gpu_temp_c),
            gpu_load_pct: round1(gpu_load_pct),
            gpu_power_w: round1(gpu_power_w),
            gpu_clock_mhz,
            gpu_vram_used_mb,
            gpu_vram_total_mb,
            fan_cpu_rpm,
            fan_gpu_rpm,
            fan_cpu_duty_pct,
            fan_gpu_duty_pct,
            system_power_w: round1(cpu_power_w + gpu_power_w + 14.0),
            battery_pct,
            ac_connected: true,
            profile: s.profile,
            fan_mode: s.fan_config.mode,
            bottlenecks,
            watchdog: WatchdogState::Healthy,
        })
    }

    fn set_profile(&self, profile: PerformanceProfile) -> HalResult<()> {
        let mut s = self.state.lock().unwrap();
        s.profile = profile;
        Ok(())
    }

    fn set_fan_config(&self, config: &FanConfig) -> HalResult<()> {
        let mut s = self.state.lock().unwrap();
        s.fan_config = config.clone();
        Ok(())
    }

    fn revert_fans_auto(&self) -> HalResult<()> {
        let mut s = self.state.lock().unwrap();
        s.fan_config.mode = FanMode::Auto;
        Ok(())
    }

    fn set_cpu_tdp(&self, pl1_watts: u32, pl2_watts: Option<u32>) -> HalResult<PowerConfig> {
        let mut s = self.state.lock().unwrap();
        let pl2 = pl2_watts.unwrap_or_else(|| (pl1_watts + 20).min(s.power.max_watts));
        if pl1_watts < s.power.min_watts || pl2 > s.power.max_watts || pl1_watts > pl2 {
            return Err(HalError::InvalidParam(format!(
                "invalid mock TDP range ({}..={} W, PL1 <= PL2)",
                s.power.min_watts, s.power.max_watts
            )));
        }
        s.power.cpu_pl1_watts = pl1_watts;
        s.power.cpu_pl2_watts = pl2;
        Ok(s.power.clone())
    }

    fn get_power_config(&self) -> HalResult<PowerConfig> {
        Ok(self.state.lock().unwrap().power.clone())
    }

    fn set_battery_limit(&self, enabled: bool, limit_pct: u8) -> HalResult<PowerConfig> {
        let mut s = self.state.lock().unwrap();
        s.power.battery_charge_limit_enabled = enabled;
        s.power.battery_charge_limit_pct = limit_pct.clamp(60, 100);
        Ok(s.power.clone())
    }

    fn get_gpu_status(&self) -> HalResult<GpuStatus> {
        Ok(self.state.lock().unwrap().gpu.clone())
    }

    fn set_gpu_mux(&self, mode: GpuMuxMode) -> HalResult<GpuStatus> {
        let mut s = self.state.lock().unwrap();
        s.gpu.pending_mode = Some(mode);
        s.gpu.reboot_required = mode != s.gpu.current_mode;
        Ok(s.gpu.clone())
    }

    fn set_rgb(&self, config: &LightingConfig) -> HalResult<()> {
        let mut s = self.state.lock().unwrap();
        s.lighting = config.clone();
        Ok(())
    }

    fn get_rgb(&self) -> HalResult<LightingConfig> {
        Ok(self.state.lock().unwrap().lighting.clone())
    }

    fn board_info(&self) -> Option<(String, String, String)> {
        Some((
            "Lomen (Mock Simulator)".into(),
            "MOCK-8C78".into(),
            "Lomen Virtual Gaming Laptop 16 [MOCK]".into(),
        ))
    }
}

fn round1(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}
