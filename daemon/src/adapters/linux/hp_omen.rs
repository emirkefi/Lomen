//! HP OMEN Linux vendor adapter (`hp-wmi` / `platform_profile` / PWM fan control / 4-zone RGB).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use lomen_protocol::{
    CapabilityManifest, FanConfig, FanMode, LightingConfig, PerformanceProfile, RgbEffect,
};

use crate::core::hal::{AdapterLayer, HalError, HalResult, HardwareAdapter};

use super::generic_hwmon::{read_trimmed, resolve_acpi_choice};

const PLATFORM_PROFILE_PATH: &str = "/sys/firmware/acpi/platform_profile";
const PLATFORM_PROFILE_CHOICES_PATH: &str = "/sys/firmware/acpi/platform_profile_choices";
const HP_WMI_RGB_DIR: &str = "/sys/devices/platform/hp-wmi/rgb_zones";

pub struct HpOmenAdapter {
    detected: bool,
    platform_supported: bool,
    platform_choices: Vec<String>,
    ppd_active: bool,
    fan1_rpm_path: Option<PathBuf>,
    fan2_rpm_path: Option<PathBuf>,
    pwm1_path: Option<PathBuf>,
    pwm1_enable_path: Option<PathBuf>,
    pwm2_path: Option<PathBuf>,
    pwm2_enable_path: Option<PathBuf>,
    zone_paths: Vec<PathBuf>,
    kbd_led_path: Option<PathBuf>,
    cached_lighting: Mutex<LightingConfig>,
}

impl HpOmenAdapter {
    pub fn probe_new() -> Self {
        let hp_wmi_loaded = Path::new("/sys/module/hp_wmi").exists()
            || Path::new("/sys/devices/platform/hp-wmi").exists();
        let vendor = read_trimmed("/sys/class/dmi/id/sys_vendor")
            .or_else(|| read_trimmed("/sys/class/dmi/id/board_vendor"))
            .unwrap_or_default()
            .to_lowercase();
        let product = read_trimmed("/sys/class/dmi/id/product_name")
            .unwrap_or_default()
            .to_lowercase();
        let detected = hp_wmi_loaded || vendor.contains("hp") || product.contains("omen");

        let platform_supported = Path::new(PLATFORM_PROFILE_PATH).exists();
        let platform_choices = fs::read_to_string(PLATFORM_PROFILE_CHOICES_PATH)
            .map(|s| s.split_whitespace().map(|c| c.to_string()).collect())
            .unwrap_or_default();
        let ppd_active = Command::new("systemctl")
            .args(["is-active", "--quiet", "power-profiles-daemon.service"])
            .status()
            .map(|st| st.success())
            .unwrap_or(false);

        let mut fan1_rpm_path = None;
        let mut fan2_rpm_path = None;
        let mut pwm1_path = None;
        let mut pwm1_enable_path = None;
        let mut pwm2_path = None;
        let mut pwm2_enable_path = None;

        if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = fs::read_to_string(path.join("name"))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if name == "hp" || name.contains("hp_wmi") || name.contains("omen") {
                    if path.join("fan1_input").exists() {
                        fan1_rpm_path = Some(path.join("fan1_input"));
                    }
                    if path.join("fan2_input").exists() {
                        fan2_rpm_path = Some(path.join("fan2_input"));
                    }
                    if path.join("pwm1").exists() {
                        pwm1_path = Some(path.join("pwm1"));
                    }
                    if path.join("pwm1_enable").exists() {
                        pwm1_enable_path = Some(path.join("pwm1_enable"));
                    }
                    if path.join("pwm2").exists() {
                        pwm2_path = Some(path.join("pwm2"));
                    }
                    if path.join("pwm2_enable").exists() {
                        pwm2_enable_path = Some(path.join("pwm2_enable"));
                    }
                }
            }
        }

        let mut zone_paths = Vec::new();
        for idx in 0..4 {
            let p = PathBuf::from(format!("{HP_WMI_RGB_DIR}/zone0{idx}"));
            if p.exists() {
                zone_paths.push(p);
            }
        }

        let kbd_led_path = fs::read_dir("/sys/class/leds").ok().and_then(|rd| {
            rd.flatten().map(|e| e.path()).find(|p| {
                let n = p.file_name().unwrap_or_default().to_string_lossy();
                n.contains("kbd_backlight") || (n.contains("hp") && n.contains("rgb"))
            })
        });

        Self {
            detected,
            platform_supported,
            platform_choices,
            ppd_active,
            fan1_rpm_path,
            fan2_rpm_path,
            pwm1_path,
            pwm1_enable_path,
            pwm2_path,
            pwm2_enable_path,
            zone_paths,
            kbd_led_path,
            cached_lighting: Mutex::new(LightingConfig::default()),
        }
    }

    fn supports_pwm(&self) -> bool {
        self.pwm1_enable_path.is_some() || self.pwm1_path.is_some()
    }

    fn supports_rgb(&self) -> bool {
        !self.zone_paths.is_empty() || self.kbd_led_path.is_some()
    }

    fn apply_pwm(&self, mode: FanMode, cpu_duty_pct: u8, gpu_duty_pct: u8) -> HalResult<()> {
        if !self.supports_pwm() {
            return Err(HalError::Unsupported(
                "No writable hp-wmi pwm1/pwm1_enable sysfs node detected".into(),
            ));
        }

        match mode {
            FanMode::Auto => {
                // hp-wmi convention: pwm1_enable = 2 -> BIOS/Auto
                if let Some(p) = &self.pwm1_enable_path {
                    fs::write(p, "2\n")
                        .map_err(|e| HalError::Hardware(format!("pwm1_enable=2: {e}")))?;
                }
                if let Some(p) = &self.pwm2_enable_path {
                    let _ = fs::write(p, "2\n");
                }
            }
            FanMode::Max => {
                // hp-wmi convention: pwm1_enable = 0 -> Max / Full-speed cooling
                if let Some(p) = &self.pwm1_enable_path {
                    fs::write(p, "0\n")
                        .map_err(|e| HalError::Hardware(format!("pwm1_enable=0: {e}")))?;
                }
                if let Some(p) = &self.pwm2_enable_path {
                    let _ = fs::write(p, "0\n");
                }
            }
            FanMode::Manual | FanMode::Curve => {
                // pwm1_enable = 1 -> Manual PWM (0..255)
                if let Some(p) = &self.pwm1_enable_path {
                    fs::write(p, "1\n")
                        .map_err(|e| HalError::Hardware(format!("pwm1_enable=1: {e}")))?;
                }
                if let Some(p) = &self.pwm1_path {
                    let val = ((cpu_duty_pct.min(100) as f32 / 100.0) * 255.0).round() as u8;
                    fs::write(p, format!("{val}\n"))
                        .map_err(|e| HalError::Hardware(format!("write pwm1: {e}")))?;
                }
                if let Some(p) = &self.pwm2_enable_path {
                    let _ = fs::write(p, "1\n");
                }
                if let Some(p) = &self.pwm2_path {
                    let val = ((gpu_duty_pct.min(100) as f32 / 100.0) * 255.0).round() as u8;
                    let _ = fs::write(p, format!("{val}\n"));
                }
            }
        }
        Ok(())
    }
}

impl HardwareAdapter for HpOmenAdapter {
    fn name(&self) -> &'static str {
        "linux-hp-omen"
    }

    fn layer(&self) -> AdapterLayer {
        AdapterLayer::Vendor
    }

    fn probe(&self) -> bool {
        self.detected
    }

    fn capabilities(&self) -> CapabilityManifest {
        let rgb_zones = if !self.zone_paths.is_empty() {
            self.zone_paths.len() as u8
        } else if self.kbd_led_path.is_some() {
            1
        } else {
            0
        };
        CapabilityManifest {
            mock_mode: false,
            os: "linux".into(),
            active_adapters: vec![self.name().into()],
            supported_profiles: if self.platform_supported {
                vec![
                    PerformanceProfile::Eco,
                    PerformanceProfile::Balanced,
                    PerformanceProfile::Performance,
                ]
            } else {
                Vec::new()
            },
            fan_rpm_read: self.fan1_rpm_path.is_some() || self.fan2_rpm_path.is_some(),
            fan_manual_control: self.supports_pwm(),
            fan_curve_control: self.supports_pwm(),
            cpu_tdp_control: false,
            cpu_tdp_min_w: 0,
            cpu_tdp_max_w: 0,
            gpu_telemetry: false,
            gpu_mux_modes: Vec::new(),
            battery_charge_limit: false,
            rgb_zones,
            rgb_effects: if rgb_zones > 0 {
                vec![RgbEffect::Static, RgbEffect::Off]
            } else {
                Vec::new()
            },
            game_profiles: true,
        }
    }

    fn set_profile(&self, profile: PerformanceProfile) -> HalResult<()> {
        if !self.platform_supported {
            return Err(HalError::Unsupported(
                "/sys/firmware/acpi/platform_profile not exposed by hp-wmi".into(),
            ));
        }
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
        let target = resolve_acpi_choice(&self.platform_choices, profile);
        fs::write(PLATFORM_PROFILE_PATH, format!("{target}\n"))
            .map_err(|e| HalError::Hardware(format!("write platform_profile ({target}): {e}")))?;
        Ok(())
    }

    fn set_fan_config(&self, config: &FanConfig) -> HalResult<()> {
        self.apply_pwm(config.mode, config.manual_cpu_pct, config.manual_gpu_pct)
    }

    fn revert_fans_auto(&self) -> HalResult<()> {
        self.apply_pwm(FanMode::Auto, 0, 0)
    }

    fn set_rgb(&self, config: &LightingConfig) -> HalResult<()> {
        if !self.supports_rgb() {
            return Err(HalError::Unsupported(
                "No HP WMI 4-zone RGB or sysfs keyboard LED node detected".into(),
            ));
        }

        if !self.zone_paths.is_empty() {
            let scale = if !config.enabled || config.effect == RgbEffect::Off {
                0.0
            } else {
                config.brightness_pct.min(100) as f32 / 100.0
            };
            for (idx, path) in self.zone_paths.iter().enumerate() {
                let c = config.zones.get(idx).or_else(|| config.zones.first()).copied();
                if let Some(c) = c {
                    let r = (c.r as f32 * scale).round() as u8;
                    let g = (c.g as f32 * scale).round() as u8;
                    let b = (c.b as f32 * scale).round() as u8;
                    let hex = format!("{r:02X}{g:02X}{b:02X}");
                    fs::write(path, hex)
                        .map_err(|e| HalError::Hardware(format!("write {}: {e}", path.display())))?;
                }
            }
        } else if let Some(led) = &self.kbd_led_path {
            let max_b: u32 = fs::read_to_string(led.join("max_brightness"))
                .ok()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(255);
            let target = if !config.enabled || config.effect == RgbEffect::Off {
                0
            } else {
                ((config.brightness_pct.min(100) as f32 / 100.0) * max_b as f32).round() as u32
            };
            fs::write(led.join("brightness"), format!("{target}\n"))
                .map_err(|e| HalError::Hardware(format!("write kbd brightness: {e}")))?;
        }

        *self.cached_lighting.lock().unwrap() = config.clone();
        Ok(())
    }

    fn get_rgb(&self) -> HalResult<LightingConfig> {
        if !self.supports_rgb() {
            return Err(HalError::Unsupported("HP OMEN RGB not detected".into()));
        }
        Ok(self.cached_lighting.lock().unwrap().clone())
    }
}
