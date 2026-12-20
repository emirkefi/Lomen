//! Generic Linux OS adapter (`/sys/class/hwmon`, Intel RAPL / `ryzenadj`,
//! `power-profiles-daemon` / ACPI `platform_profile`, battery, and GPU).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use chrono::Utc;
use lomen_protocol::{
    BottleneckFlag, CapabilityManifest, FanMode, GpuMuxMode, GpuStatus, PerformanceProfile,
    PowerConfig, TelemetryFrame, WatchdogState,
};

use crate::core::hal::{AdapterLayer, HalError, HalResult, HardwareAdapter};

const PLATFORM_PROFILE_PATH: &str = "/sys/firmware/acpi/platform_profile";
const PLATFORM_PROFILE_CHOICES_PATH: &str = "/sys/firmware/acpi/platform_profile_choices";
const INTEL_RAPL_DIR: &str = "/sys/class/powercap/intel-rapl:0";

struct CpuStatPrev {
    idle: u64,
    total: u64,
}

pub struct GenericHwmonAdapter {
    cpu_temp_path: Option<PathBuf>,
    gpu_temp_path: Option<PathBuf>,
    fan1_rpm_path: Option<PathBuf>,
    fan2_rpm_path: Option<PathBuf>,
    rapl_dir: Option<PathBuf>,
    has_ryzenadj: bool,
    battery_limit_path: Option<PathBuf>,
    battery_capacity_path: Option<PathBuf>,
    ac_online_path: Option<PathBuf>,
    platform_profile_supported: bool,
    platform_profile_choices: Vec<String>,
    ppd_active: bool,
    has_nvidia_smi: bool,
    has_supergfxctl: bool,
    has_envycontrol: bool,
    gpu_name: String,
    gpu_driver: String,
    last_cpu_stat: Mutex<Option<CpuStatPrev>>,
}

impl GenericHwmonAdapter {
    pub fn probe_new() -> Self {
        let mut cpu_temp_path = None;
        let mut gpu_temp_path = None;
        let mut fan1_rpm_path = None;
        let mut fan2_rpm_path = None;

        if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = fs::read_to_string(path.join("name"))
                    .unwrap_or_default()
                    .trim()
                    .to_string();

                if matches!(name.as_str(), "coretemp" | "k10temp" | "zenpower")
                    && cpu_temp_path.is_none()
                    && path.join("temp1_input").exists()
                {
                    cpu_temp_path = Some(path.join("temp1_input"));
                }
                if matches!(name.as_str(), "amdgpu" | "nouveau")
                    && gpu_temp_path.is_none()
                    && path.join("temp1_input").exists()
                {
                    gpu_temp_path = Some(path.join("temp1_input"));
                }
                if fan1_rpm_path.is_none() && path.join("fan1_input").exists() {
                    fan1_rpm_path = Some(path.join("fan1_input"));
                }
                if fan2_rpm_path.is_none() && path.join("fan2_input").exists() {
                    fan2_rpm_path = Some(path.join("fan2_input"));
                }
            }
        }

        if cpu_temp_path.is_none() {
            let acpi = PathBuf::from("/sys/class/thermal/thermal_zone0/temp");
            if acpi.exists() {
                cpu_temp_path = Some(acpi);
            }
        }

        let rapl_dir = Path::new(INTEL_RAPL_DIR)
            .exists()
            .then(|| PathBuf::from(INTEL_RAPL_DIR));
        let has_ryzenadj = cmd_exists("ryzenadj");

        let battery_limit_path = [
            "/sys/class/power_supply/BAT0/charge_control_end_threshold",
            "/sys/class/power_supply/BAT1/charge_control_end_threshold",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.exists());

        let battery_capacity_path = [
            "/sys/class/power_supply/BAT0/capacity",
            "/sys/class/power_supply/BAT1/capacity",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.exists());

        let ac_online_path = [
            "/sys/class/power_supply/AC/online",
            "/sys/class/power_supply/ADP1/online",
            "/sys/class/power_supply/ACAD/online",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.exists());

        let platform_profile_supported = Path::new(PLATFORM_PROFILE_PATH).exists();
        let platform_profile_choices = fs::read_to_string(PLATFORM_PROFILE_CHOICES_PATH)
            .map(|s| s.split_whitespace().map(|c| c.to_string()).collect())
            .unwrap_or_default();
        let ppd_active = Command::new("systemctl")
            .args(["is-active", "--quiet", "power-profiles-daemon.service"])
            .status()
            .map(|st| st.success())
            .unwrap_or(false);

        let has_nvidia_smi = cmd_exists("nvidia-smi");
        let has_supergfxctl = cmd_exists("supergfxctl");
        let has_envycontrol = cmd_exists("envycontrol");
        let (gpu_name, gpu_driver) = if has_nvidia_smi {
            query_nvidia_info().unwrap_or_else(|| ("NVIDIA GPU".into(), "unknown".into()))
        } else {
            ("Integrated / DRM GPU".into(), "kernel-drm".into())
        };

        Self {
            cpu_temp_path,
            gpu_temp_path,
            fan1_rpm_path,
            fan2_rpm_path,
            rapl_dir,
            has_ryzenadj,
            battery_limit_path,
            battery_capacity_path,
            ac_online_path,
            platform_profile_supported,
            platform_profile_choices,
            ppd_active,
            has_nvidia_smi,
            has_supergfxctl,
            has_envycontrol,
            gpu_name,
            gpu_driver,
            last_cpu_stat: Mutex::new(None),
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

    fn read_profile(&self) -> PerformanceProfile {
        if let Ok(raw) = fs::read_to_string(PLATFORM_PROFILE_PATH) {
            return parse_acpi_profile(raw.trim());
        }
        PerformanceProfile::Balanced
    }

    fn read_battery(&self) -> (u8, bool) {
        let pct = self
            .battery_capacity_path
            .as_deref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| s.trim().parse::<u8>().ok())
            .unwrap_or(100);
        let ac = self
            .ac_online_path
            .as_deref()
            .and_then(|p| fs::read_to_string(p).ok())
            .map(|s| s.trim() == "1")
            .unwrap_or(true);
        (pct, ac)
    }

    fn sample_nvidia(&self) -> Option<(f32, f32, f32, u32, u32, u32)> {
        if !self.has_nvidia_smi {
            return None;
        }
        let out = Command::new("nvidia-smi")
            .args([
                "--query-gpu=temperature.gpu,utilization.gpu,power.draw,clocks.gr,memory.used,memory.total",
                "--format=csv,noheader,nounits",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let line = String::from_utf8_lossy(&out.stdout);
        let parts: Vec<&str> = line.lines().next()?.split(',').map(|s| s.trim()).collect();
        if parts.len() < 6 {
            return None;
        }
        Some((
            parts[0].parse().unwrap_or(0.0),
            parts[1].parse().unwrap_or(0.0),
            parts[2].parse().unwrap_or(0.0),
            parts[3].parse().unwrap_or(0),
            parts[4].parse().unwrap_or(0),
            parts[5].parse().unwrap_or(0),
        ))
    }

    fn detect_mux_mode(&self) -> GpuMuxMode {
        if self.has_supergfxctl {
            if let Ok(out) = Command::new("supergfxctl").arg("-g").output() {
                let s = String::from_utf8_lossy(&out.stdout).to_lowercase();
                if s.contains("integrated") {
                    return GpuMuxMode::Integrated;
                } else if s.contains("dedicated") || s.contains("dgpu") {
                    return GpuMuxMode::Dedicated;
                }
            }
        }
        if self.has_envycontrol {
            if let Ok(out) = Command::new("envycontrol").arg("-q").output() {
                let s = String::from_utf8_lossy(&out.stdout).to_lowercase();
                if s.contains("integrated") {
                    return GpuMuxMode::Integrated;
                } else if s.contains("nvidia") {
                    return GpuMuxMode::Dedicated;
                }
            }
        }
        GpuMuxMode::Hybrid
    }
}

impl HardwareAdapter for GenericHwmonAdapter {
    fn name(&self) -> &'static str {
        "linux-generic-hwmon"
    }

    fn layer(&self) -> AdapterLayer {
        AdapterLayer::GenericOs
    }

    fn probe(&self) -> bool {
        true
    }

    fn capabilities(&self) -> CapabilityManifest {
        let supports_profiles = self.platform_profile_supported || self.ppd_active;
        let supports_tdp = self.rapl_dir.is_some() || self.has_ryzenadj;
        let supports_mux = self.has_supergfxctl || self.has_envycontrol;
        CapabilityManifest {
            mock_mode: false,
            os: "linux".into(),
            active_adapters: vec![self.name().into()],
            supported_profiles: if supports_profiles {
                vec![
                    PerformanceProfile::Eco,
                    PerformanceProfile::Balanced,
                    PerformanceProfile::Performance,
                ]
            } else {
                Vec::new()
            },
            fan_rpm_read: self.fan1_rpm_path.is_some() || self.fan2_rpm_path.is_some(),
            fan_manual_control: false,
            fan_curve_control: false,
            cpu_tdp_control: supports_tdp,
            cpu_tdp_min_w: if supports_tdp { 15 } else { 0 },
            cpu_tdp_max_w: if supports_tdp { 115 } else { 0 },
            gpu_telemetry: self.has_nvidia_smi || self.gpu_temp_path.is_some(),
            gpu_mux_modes: if supports_mux {
                vec![
                    GpuMuxMode::Hybrid,
                    GpuMuxMode::Dedicated,
                    GpuMuxMode::Integrated,
                ]
            } else {
                Vec::new()
            },
            battery_charge_limit: self.battery_limit_path.is_some(),
            rgb_zones: 0,
            rgb_effects: Vec::new(),
            game_profiles: true,
        }
    }

    fn read_telemetry(&self) -> HalResult<TelemetryFrame> {
        let cpu_temp_c = self
            .cpu_temp_path
            .as_deref()
            .and_then(read_millideg_c)
            .unwrap_or(0.0);
        let cpu_load_pct = self.read_cpu_load_pct();
        let fan_cpu_rpm = self
            .fan1_rpm_path
            .as_deref()
            .and_then(read_u32)
            .unwrap_or(0);
        let fan_gpu_rpm = self
            .fan2_rpm_path
            .as_deref()
            .and_then(read_u32)
            .unwrap_or(0);
        let (battery_pct, ac_connected) = self.read_battery();
        let profile = self.read_profile();

        let (gpu_temp_c, gpu_load_pct, gpu_power_w, gpu_clock_mhz, gpu_vram_used_mb, gpu_vram_total_mb) =
            if let Some(g) = self.sample_nvidia() {
                g
            } else {
                let t = self
                    .gpu_temp_path
                    .as_deref()
                    .and_then(read_millideg_c)
                    .unwrap_or(0.0);
                (t, 0.0, 0.0, 0, 0, 0)
            };

        let cpu_freq_mhz = fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq")
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .map(|khz| khz / 1000)
            .unwrap_or(0);
        let cpu_power_w = (cpu_load_pct * 0.45 + 8.0).round();

        let mut bottlenecks = Vec::new();
        if cpu_temp_c >= 92.0 || gpu_temp_c >= 88.0 {
            bottlenecks.push(BottleneckFlag::ThermalThrottle);
        }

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
            fan_mode: FanMode::Auto,
            bottlenecks,
            watchdog: WatchdogState::Healthy,
        })
    }

    fn set_profile(&self, profile: PerformanceProfile) -> HalResult<()> {
        if self.ppd_active {
            let ppd_name = match profile {
                PerformanceProfile::Eco => "power-saver",
                PerformanceProfile::Balanced => "balanced",
                PerformanceProfile::Performance => "performance",
            };
            if let Ok(st) = Command::new("powerprofilesctl").args(["set", ppd_name]).status() {
                if st.success() {
                    return Ok(());
                }
            }
        }

        if !self.platform_profile_supported {
            return Err(HalError::Unsupported(
                "Neither power-profiles-daemon nor /sys/firmware/acpi/platform_profile available"
                    .into(),
            ));
        }

        let target = resolve_acpi_choice(&self.platform_profile_choices, profile);
        fs::write(PLATFORM_PROFILE_PATH, format!("{target}\n"))
            .map_err(|e| HalError::Hardware(format!("write platform_profile ({target}): {e}")))?;
        Ok(())
    }

    fn get_power_config(&self) -> HalResult<PowerConfig> {
        let mut pl1 = 45;
        let mut pl2 = 65;
        let mut backend = "unsupported".to_string();

        if let Some(dir) = &self.rapl_dir {
            backend = "intel-rapl".to_string();
            if let Some(uw) = read_u64(&dir.join("constraint_0_power_limit_uw")) {
                pl1 = (uw / 1_000_000) as u32;
            }
            if let Some(uw) = read_u64(&dir.join("constraint_1_power_limit_uw")) {
                pl2 = (uw / 1_000_000) as u32;
            }
        } else if self.has_ryzenadj {
            backend = "ryzenadj".to_string();
        }

        let (bat_enabled, bat_pct) = self
            .battery_limit_path
            .as_deref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| s.trim().parse::<u8>().ok())
            .map(|pct| (pct < 100, pct))
            .unwrap_or((false, 80));

        Ok(PowerConfig {
            cpu_pl1_watts: pl1,
            cpu_pl2_watts: pl2.max(pl1),
            min_watts: 15,
            max_watts: 115,
            battery_charge_limit_enabled: bat_enabled,
            battery_charge_limit_pct: bat_pct,
            backend,
        })
    }

    fn set_cpu_tdp(&self, pl1_watts: u32, pl2_watts: Option<u32>) -> HalResult<PowerConfig> {
        let pl2 = pl2_watts.unwrap_or_else(|| (pl1_watts + 20).min(150));
        if pl1_watts < 10 || pl2 > 150 || pl1_watts > pl2 {
            return Err(HalError::InvalidParam(
                "Invalid TDP range (require 10 <= PL1 <= PL2 <= 150)".into(),
            ));
        }

        if let Some(dir) = &self.rapl_dir {
            let pl1_uw = (pl1_watts as u64) * 1_000_000;
            let pl2_uw = (pl2 as u64) * 1_000_000;
            fs::write(dir.join("constraint_0_power_limit_uw"), format!("{pl1_uw}\n"))
                .map_err(|e| HalError::Hardware(format!("write RAPL PL1: {e}")))?;
            let pl2_path = dir.join("constraint_1_power_limit_uw");
            if pl2_path.exists() {
                let _ = fs::write(pl2_path, format!("{pl2_uw}\n"));
            }
            return self.get_power_config();
        }

        if self.has_ryzenadj {
            let pl1_mw = (pl1_watts * 1000).to_string();
            let pl2_mw = (pl2 * 1000).to_string();
            let status = Command::new("ryzenadj")
                .args(["--stapm-limit", &pl1_mw, "--fast-limit", &pl2_mw])
                .status()
                .map_err(|e| HalError::Hardware(format!("spawn ryzenadj: {e}")))?;
            if !status.success() {
                return Err(HalError::Hardware("ryzenadj exited with non-zero status".into()));
            }
            let mut cfg = self.get_power_config()?;
            cfg.cpu_pl1_watts = pl1_watts;
            cfg.cpu_pl2_watts = pl2;
            return Ok(cfg);
        }

        Err(HalError::Unsupported(
            "Neither Intel RAPL nor ryzenadj detected".into(),
        ))
    }

    fn set_battery_limit(&self, enabled: bool, limit_pct: u8) -> HalResult<PowerConfig> {
        let Some(path) = &self.battery_limit_path else {
            return Err(HalError::Unsupported(
                "charge_control_end_threshold not exposed by kernel battery driver".into(),
            ));
        };
        let target = if enabled { limit_pct.clamp(60, 95) } else { 100 };
        fs::write(path, format!("{target}\n"))
            .map_err(|e| HalError::Hardware(format!("write battery limit: {e}")))?;
        self.get_power_config()
    }

    fn get_gpu_status(&self) -> HalResult<GpuStatus> {
        let current_mode = self.detect_mux_mode();
        let supports_mux = self.has_supergfxctl || self.has_envycontrol;
        let mux_backend = if self.has_supergfxctl {
            "supergfxctl"
        } else if self.has_envycontrol {
            "envycontrol"
        } else {
            "none"
        };
        Ok(GpuStatus {
            name: self.gpu_name.clone(),
            driver: self.gpu_driver.clone(),
            current_mode,
            pending_mode: None,
            reboot_required: false,
            mux_backend: mux_backend.into(),
            supported_modes: if supports_mux {
                vec![
                    GpuMuxMode::Hybrid,
                    GpuMuxMode::Dedicated,
                    GpuMuxMode::Integrated,
                ]
            } else {
                vec![current_mode]
            },
        })
    }

    fn set_gpu_mux(&self, mode: GpuMuxMode) -> HalResult<GpuStatus> {
        if self.has_supergfxctl {
            let arg = match mode {
                GpuMuxMode::Hybrid => "Hybrid",
                GpuMuxMode::Dedicated => "AsusMuxDgpu",
                GpuMuxMode::Integrated => "Integrated",
            };
            let st = Command::new("supergfxctl")
                .args(["-m", arg])
                .status()
                .map_err(|e| HalError::Hardware(format!("supergfxctl: {e}")))?;
            if !st.success() {
                return Err(HalError::Hardware("supergfxctl failed to switch mode".into()));
            }
            let mut status = self.get_gpu_status()?;
            status.pending_mode = Some(mode);
            status.reboot_required = true;
            return Ok(status);
        }

        if self.has_envycontrol {
            let arg = match mode {
                GpuMuxMode::Hybrid => "hybrid",
                GpuMuxMode::Dedicated => "nvidia",
                GpuMuxMode::Integrated => "integrated",
            };
            let st = Command::new("envycontrol")
                .args(["-s", arg])
                .status()
                .map_err(|e| HalError::Hardware(format!("envycontrol: {e}")))?;
            if !st.success() {
                return Err(HalError::Hardware("envycontrol failed to switch mode".into()));
            }
            let mut status = self.get_gpu_status()?;
            status.pending_mode = Some(mode);
            status.reboot_required = true;
            return Ok(status);
        }

        Err(HalError::Unsupported(
            "Neither supergfxctl nor envycontrol is installed".into(),
        ))
    }

    fn board_info(&self) -> Option<(String, String, String)> {
        let vendor = read_trimmed("/sys/class/dmi/id/board_vendor").unwrap_or_else(|| "Unknown".into());
        let board = read_trimmed("/sys/class/dmi/id/board_name").unwrap_or_else(|| "Unknown".into());
        let product = read_trimmed("/sys/class/dmi/id/product_name").unwrap_or_else(|| "Unknown".into());
        Some((vendor, board, product))
    }
}

pub(crate) fn parse_acpi_profile(raw: &str) -> PerformanceProfile {
    match raw.trim() {
        "low-power" | "quiet" | "cool" => PerformanceProfile::Eco,
        "performance" => PerformanceProfile::Performance,
        _ => PerformanceProfile::Balanced,
    }
}

pub(crate) fn resolve_acpi_choice<'a>(
    choices: &'a [String],
    profile: PerformanceProfile,
) -> &'a str {
    let preferred = match profile {
        PerformanceProfile::Eco => "low-power",
        PerformanceProfile::Balanced => "balanced",
        PerformanceProfile::Performance => "performance",
    };
    if choices.iter().any(|c| c == preferred) {
        return preferred;
    }
    if profile == PerformanceProfile::Eco {
        for alt in ["quiet", "cool", "low-power"] {
            if choices.iter().any(|c| c == alt) {
                return alt;
            }
        }
    }
    preferred
}

pub(crate) fn read_millideg_c(path: &Path) -> Option<f32> {
    let raw = fs::read_to_string(path).ok()?;
    let milli: f32 = raw.trim().parse().ok()?;
    Some((milli / 1000.0 * 10.0).round() / 10.0)
}

pub(crate) fn read_u32(path: &Path) -> Option<u32> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

pub(crate) fn read_u64(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

pub(crate) fn read_trimmed(path: &str) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn cmd_exists(name: &str) -> bool {
    Command::new("which")
        .arg(name)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn query_nvidia_info() -> Option<(String, String)> {
    let out = Command::new("nvidia-smi")
        .args(["--query-gpu=name,driver_version", "--format=csv,noheader"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&out.stdout);
    let mut parts = line.lines().next()?.split(',');
    let name = parts.next()?.trim().to_string();
    let driver = parts.next().unwrap_or("unknown").trim().to_string();
    Some((name, driver))
}
