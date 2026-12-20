use std::fs;
use std::path::{Path, PathBuf};

use omend_ipc::{FanMode, HwmonNodeInfo};

use super::{HalError, HalResult};

pub struct HwmonHal {
    pub nodes: Vec<HwmonNodeInfo>,
    pub cpu_temp_path: Option<PathBuf>,
    pub gpu_temp_path: Option<PathBuf>,
    pub fan1_rpm_path: Option<PathBuf>,
    pub fan2_rpm_path: Option<PathBuf>,
    pub pwm1_path: Option<PathBuf>,
    pub pwm1_enable_path: Option<PathBuf>,
    pub pwm2_path: Option<PathBuf>,
    pub pwm2_enable_path: Option<PathBuf>,
}

impl HwmonHal {
    pub fn probe() -> Self {
        let mut nodes = Vec::new();
        let mut cpu_temp_path = None;
        let mut gpu_temp_path = None;
        let mut fan1_rpm_path = None;
        let mut fan2_rpm_path = None;
        let mut pwm1_path = None;
        let mut pwm1_enable_path = None;
        let mut pwm2_path = None;
        let mut pwm2_enable_path = None;

        let Ok(entries) = fs::read_dir("/sys/class/hwmon") else {
            return Self {
                nodes,
                cpu_temp_path,
                gpu_temp_path,
                fan1_rpm_path,
                fan2_rpm_path,
                pwm1_path,
                pwm1_enable_path,
                pwm2_path,
                pwm2_enable_path,
            };
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let name = fs::read_to_string(path.join("name"))
                .unwrap_or_default()
                .trim()
                .to_string();

            let mut sensors = Vec::new();
            if let Ok(files) = fs::read_dir(&path) {
                for f in files.flatten() {
                    let fname = f.file_name().to_string_lossy().to_string();
                    if fname.starts_with("temp")
                        || fname.starts_with("fan")
                        || fname.starts_with("pwm")
                    {
                        sensors.push(fname);
                    }
                }
            }
            sensors.sort();

            if matches!(name.as_str(), "coretemp" | "k10temp" | "zenpower") && cpu_temp_path.is_none()
            {
                let candidate = path.join("temp1_input");
                if candidate.exists() {
                    cpu_temp_path = Some(candidate);
                }
            }
            if matches!(name.as_str(), "amdgpu" | "nouveau") && gpu_temp_path.is_none() {
                let candidate = path.join("temp1_input");
                if candidate.exists() {
                    gpu_temp_path = Some(candidate);
                }
            }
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

            nodes.push(HwmonNodeInfo {
                path: path.display().to_string(),
                name,
                sensors,
            });
        }

        // Fallback to any ACPI thermal zone if no dedicated coretemp/k10temp found
        if cpu_temp_path.is_none() {
            let acpi = PathBuf::from("/sys/class/thermal/thermal_zone0/temp");
            if acpi.exists() {
                cpu_temp_path = Some(acpi);
            }
        }

        Self {
            nodes,
            cpu_temp_path,
            gpu_temp_path,
            fan1_rpm_path,
            fan2_rpm_path,
            pwm1_path,
            pwm1_enable_path,
            pwm2_path,
            pwm2_enable_path,
        }
    }

    pub fn supports_fan_rpm(&self) -> bool {
        self.fan1_rpm_path.is_some() || self.fan2_rpm_path.is_some()
    }

    pub fn supports_pwm_control(&self) -> bool {
        self.pwm1_enable_path.is_some() || self.pwm1_path.is_some()
    }

    pub fn read_cpu_temp_c(&self) -> f32 {
        self.cpu_temp_path
            .as_deref()
            .and_then(read_millideg_c)
            .unwrap_or(0.0)
    }

    pub fn read_gpu_temp_c(&self) -> Option<f32> {
        self.gpu_temp_path.as_deref().and_then(read_millideg_c)
    }

    pub fn read_fan_rpms(&self) -> (u32, u32) {
        let f1 = self
            .fan1_rpm_path
            .as_deref()
            .and_then(read_u32)
            .unwrap_or(0);
        let f2 = self
            .fan2_rpm_path
            .as_deref()
            .and_then(read_u32)
            .unwrap_or(0);
        (f1, f2)
    }

    pub fn apply_pwm(&self, mode: FanMode, cpu_duty_pct: u8, gpu_duty_pct: u8) -> HalResult<()> {
        if !self.supports_pwm_control() {
            return Err(HalError::Unsupported(
                "No writable hp-wmi pwm1/pwm1_enable sysfs node detected".into(),
            ));
        }

        match mode {
            FanMode::Auto => {
                // hp-wmi convention: pwm1_enable = 2 -> BIOS/Auto
                if let Some(p) = &self.pwm1_enable_path {
                    fs::write(p, "2\n").map_err(|e| HalError::Io(format!("pwm1_enable=2: {e}")))?;
                }
                if let Some(p) = &self.pwm2_enable_path {
                    let _ = fs::write(p, "2\n");
                }
            }
            FanMode::Max => {
                // hp-wmi convention: pwm1_enable = 0 -> Max / Full-speed cooling
                if let Some(p) = &self.pwm1_enable_path {
                    fs::write(p, "0\n").map_err(|e| HalError::Io(format!("pwm1_enable=0: {e}")))?;
                }
                if let Some(p) = &self.pwm2_enable_path {
                    let _ = fs::write(p, "0\n");
                }
            }
            FanMode::Manual | FanMode::Curve => {
                // pwm1_enable = 1 -> Manual PWM (0..255)
                if let Some(p) = &self.pwm1_enable_path {
                    fs::write(p, "1\n").map_err(|e| HalError::Io(format!("pwm1_enable=1: {e}")))?;
                }
                if let Some(p) = &self.pwm1_path {
                    let val = ((cpu_duty_pct.min(100) as f32 / 100.0) * 255.0).round() as u8;
                    fs::write(p, format!("{val}\n"))
                        .map_err(|e| HalError::Io(format!("write pwm1: {e}")))?;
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

fn read_millideg_c(path: &Path) -> Option<f32> {
    let raw = fs::read_to_string(path).ok()?;
    let milli: f32 = raw.trim().parse().ok()?;
    Some((milli / 1000.0 * 10.0).round() / 10.0)
}

fn read_u32(path: &Path) -> Option<u32> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}
