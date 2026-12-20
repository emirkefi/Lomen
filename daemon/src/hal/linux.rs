use std::fs;
use std::path::Path;
use std::sync::Mutex;

use chrono::Utc;
use omend_ipc::{
    CapabilityManifest, DoctorReport, FanMode, GpuMuxMode, GpuStatus, LightingConfig,
    PerformanceProfile, PowerConfig, TelemetryFrame, WatchdogState, IPC_PROTOCOL_VERSION,
};

use super::gpu::GpuHal;
use super::hwmon::HwmonHal;
use super::platform::PlatformProfileHal;
use super::power::PowerHal;
use super::rgb::RgbAndKeyHal;
use super::{HalResult, HardwareBackend};

struct CpuStatPrev {
    idle: u64,
    total: u64,
}

/// Real Linux hardware backend probing `hp-wmi`, `hwmon`, Intel RAPL / RyzenAdj,
/// `nvidia-smi` / DRM, `supergfxctl` / `envycontrol`, and keyboard RGB / `evdev`.
pub struct LinuxHardwareBackend {
    platform: PlatformProfileHal,
    hwmon: HwmonHal,
    power: PowerHal,
    gpu: GpuHal,
    rgb: RgbAndKeyHal,
    last_cpu_stat: Mutex<Option<CpuStatPrev>>,
    cached_fan_mode: Mutex<FanMode>,
    cached_lighting: Mutex<LightingConfig>,
}

impl LinuxHardwareBackend {
    pub fn probe() -> Self {
        Self {
            platform: PlatformProfileHal::probe(),
            hwmon: HwmonHal::probe(),
            power: PowerHal::probe(),
            gpu: GpuHal::probe(),
            rgb: RgbAndKeyHal::probe(),
            last_cpu_stat: Mutex::new(None),
            cached_fan_mode: Mutex::new(FanMode::Auto),
            cached_lighting: Mutex::new(LightingConfig::default()),
        }
    }

    fn read_cpu_load_pct(&self) -> f32 {
        let Ok(raw) = fs::read_to_string("/proc/stat") else {
            return 0.0;
        };
        let Some(line) = raw.lines().next() else {
            return 0.0;
        };
        let vals: Vec<u64> = line
            .split_whitespace()
            .skip(1)
            .filter_map(|v| v.parse().ok())
            .collect();
        if vals.len() < 4 {
            return 0.0;
        }
        let idle = vals[3] + vals.get(4).copied().unwrap_or(0);
        let total: u64 = vals.iter().sum();

        let mut prev = self.last_cpu_stat.lock().unwrap();
        let pct = if let Some(p) = &*prev {
            let dt = total.saturating_sub(p.total);
            let di = idle.saturating_sub(p.idle);
            if dt > 0 {
                ((dt.saturating_sub(di)) as f32 / dt as f32) * 100.0
            } else {
                0.0
            }
        } else {
            0.0
        };
        *prev = Some(CpuStatPrev { idle, total });
        (pct * 10.0).round() / 10.0
    }
}

impl HardwareBackend for LinuxHardwareBackend {
    fn is_mock(&self) -> bool {
        false
    }

    fn capabilities(&self) -> CapabilityManifest {
        CapabilityManifest {
            mock_mode: false,
            platform_profile: self.platform.supported,
            fan_rpm_read: self.hwmon.supports_fan_rpm(),
            fan_manual_control: self.hwmon.supports_pwm_control(),
            fan_curve_control: self.hwmon.supports_pwm_control(),
            cpu_tdp_control: self.power.supports_tdp(),
            gpu_telemetry: self.gpu.has_nvidia_smi || self.hwmon.gpu_temp_path.is_some(),
            gpu_mux_switch: self.gpu.supports_mux(),
            battery_charge_limit: self.power.supports_battery_limit(),
            keyboard_rgb: self.rgb.supports_rgb(),
            keyboard_rgb_zones: if !self.rgb.zone_paths.is_empty() {
                self.rgb.zone_paths.len() as u8
            } else if self.rgb.kbd_led_path.is_some() {
                1
            } else {
                0
            },
            omen_key_listener: self.rgb.omen_key_device.is_some(),
        }
    }

    fn doctor_report(&self) -> DoctorReport {
        let board_vendor = read_trimmed("/sys/class/dmi/id/board_vendor").unwrap_or_else(|| "Unknown".into());
        let board_name = read_trimmed("/sys/class/dmi/id/board_name").unwrap_or_else(|| "Unknown".into());
        let product_name = read_trimmed("/sys/class/dmi/id/product_name").unwrap_or_else(|| "Unknown".into());
        let kernel_version = read_trimmed("/proc/sys/kernel/osrelease").unwrap_or_else(|| "Unknown".into());
        let hp_wmi_loaded = Path::new("/sys/module/hp_wmi").exists()
            || Path::new("/sys/devices/platform/hp-wmi").exists();

        let mut warnings = Vec::new();
        if !hp_wmi_loaded {
            warnings.push("Kernel module `hp-wmi` does not appear loaded. Fan control and HP platform profiles may be unavailable.".into());
        }
        if self.platform.ppd_active {
            warnings.push("`power-profiles-daemon` is active; omend will delegate profile switches via `powerprofilesctl` to avoid conflicts.".into());
        }
        if !self.hwmon.supports_pwm_control() {
            warnings.push("No writable `pwm1`/`pwm1_enable` node found under hp-wmi hwmon. Manual fan curves are disabled for this board.".into());
        }

        DoctorReport {
            daemon_version: env!("CARGO_PKG_VERSION").to_string(),
            protocol_version: IPC_PROTOCOL_VERSION.to_string(),
            mock_mode: false,
            board_vendor,
            board_name,
            product_name,
            kernel_version,
            hp_wmi_loaded,
            power_profiles_daemon_active: self.platform.ppd_active,
            platform_profile_path: self.platform.path.clone(),
            available_platform_profiles: self.platform.choices.clone(),
            hwmon_nodes: self.hwmon.nodes.clone(),
            rapl_path: self.power.rapl_dir.as_ref().map(|p| p.display().to_string()),
            gpu_backend: format!(
                "{} / mux:{}",
                if self.gpu.has_nvidia_smi { "nvidia-smi" } else { "drm-sysfs" },
                self.gpu.mux_backend()
            ),
            rgb_backend: self.rgb.backend_name().to_string(),
            omen_key_device: self.rgb.omen_key_device.clone(),
            capabilities: self.capabilities(),
            warnings,
        }
    }

    fn sample_telemetry(&self) -> HalResult<TelemetryFrame> {
        let cpu_temp_c = self.hwmon.read_cpu_temp_c();
        let cpu_load_pct = self.read_cpu_load_pct();
        let (fan_cpu_rpm, fan_gpu_rpm) = self.hwmon.read_fan_rpms();
        let (battery_pct, ac_connected) = self.power.read_battery();
        let profile = self.platform.read().unwrap_or(PerformanceProfile::Balanced);
        let fan_mode = *self.cached_fan_mode.lock().unwrap();

        let gpu_sample = self.gpu.sample_telemetry();
        let gpu_temp_c = gpu_sample
            .as_ref()
            .map(|g| g.temp_c)
            .or_else(|| self.hwmon.read_gpu_temp_c())
            .unwrap_or(0.0);
        let gpu_load_pct = gpu_sample.as_ref().map(|g| g.load_pct).unwrap_or(0.0);
        let gpu_power_w = gpu_sample.as_ref().map(|g| g.power_w).unwrap_or(0.0);
        let gpu_clock_mhz = gpu_sample.as_ref().map(|g| g.clock_mhz).unwrap_or(0);
        let gpu_vram_used_mb = gpu_sample.as_ref().map(|g| g.vram_used_mb).unwrap_or(0);
        let gpu_vram_total_mb = gpu_sample.as_ref().map(|g| g.vram_total_mb).unwrap_or(0);

        let cpu_freq_mhz = read_cpu_freq_mhz();
        let cpu_power_w = (cpu_load_pct * 0.45 + 8.0).round();

        Ok(TelemetryFrame {
            timestamp: Utc::now(),
            cpu_temp_c,
            cpu_load_pct,
            cpu_power_w,
            cpu_freq_mhz,
            gpu_temp_c,
            gpu_load_pct,
            gpu_power_w,
            gpu_clock_mhz,
            gpu_vram_used_mb,
            gpu_vram_total_mb,
            fan_cpu_rpm,
            fan_gpu_rpm,
            fan_cpu_duty_pct: ((fan_cpu_rpm as f32 / 5800.0) * 100.0).clamp(0.0, 100.0) as u8,
            fan_gpu_duty_pct: ((fan_gpu_rpm as f32 / 5800.0) * 100.0).clamp(0.0, 100.0) as u8,
            system_power_w: ((cpu_power_w + gpu_power_w + 12.0) * 10.0).round() / 10.0,
            battery_pct,
            ac_connected,
            profile,
            fan_mode,
            watchdog: WatchdogState::Healthy,
        })
    }

    fn get_profile(&self) -> HalResult<PerformanceProfile> {
        self.platform.read()
    }

    fn set_profile(&self, profile: PerformanceProfile) -> HalResult<PerformanceProfile> {
        self.platform.write(profile)
    }

    fn apply_fan_control(
        &self,
        mode: FanMode,
        cpu_duty_pct: u8,
        gpu_duty_pct: u8,
    ) -> HalResult<()> {
        self.hwmon.apply_pwm(mode, cpu_duty_pct, gpu_duty_pct)?;
        *self.cached_fan_mode.lock().unwrap() = mode;
        Ok(())
    }

    fn revert_fans_to_auto(&self) -> HalResult<()> {
        if self.hwmon.supports_pwm_control() {
            self.hwmon.apply_pwm(FanMode::Auto, 0, 0)?;
        }
        *self.cached_fan_mode.lock().unwrap() = FanMode::Auto;
        Ok(())
    }

    fn get_power_config(&self) -> HalResult<PowerConfig> {
        Ok(self.power.read_config())
    }

    fn set_tdp(&self, pl1_watts: u32, pl2_watts: u32) -> HalResult<PowerConfig> {
        self.power.set_tdp(pl1_watts, pl2_watts)
    }

    fn set_battery_charge_limit(&self, enabled: bool, limit_pct: u8) -> HalResult<PowerConfig> {
        self.power.set_battery_limit(enabled, limit_pct)
    }

    fn get_gpu_status(&self) -> HalResult<GpuStatus> {
        Ok(self.gpu.status())
    }

    fn set_gpu_mux_mode(&self, mode: GpuMuxMode) -> HalResult<GpuStatus> {
        self.gpu.set_mux_mode(mode)
    }

    fn get_lighting(&self) -> HalResult<LightingConfig> {
        Ok(self.cached_lighting.lock().unwrap().clone())
    }

    fn set_lighting(&self, cfg: LightingConfig) -> HalResult<LightingConfig> {
        self.rgb.apply(&cfg)?;
        *self.cached_lighting.lock().unwrap() = cfg.clone();
        Ok(cfg)
    }
}

fn read_trimmed(path: &str) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn read_cpu_freq_mhz() -> u32 {
    fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq")
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .map(|khz| khz / 1000)
        .unwrap_or(0)
}
