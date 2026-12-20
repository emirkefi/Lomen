use std::process::Command;

use omend_ipc::{GpuMuxMode, GpuStatus};

use super::{HalError, HalResult};

pub struct GpuTelemetrySample {
    pub temp_c: f32,
    pub load_pct: f32,
    pub power_w: f32,
    pub clock_mhz: u32,
    pub vram_used_mb: u32,
    pub vram_total_mb: u32,
}

pub struct GpuHal {
    pub has_nvidia_smi: bool,
    pub has_supergfxctl: bool,
    pub has_envycontrol: bool,
    pub gpu_name: String,
    pub driver_version: String,
}

impl GpuHal {
    pub fn probe() -> Self {
        let has_nvidia_smi = cmd_exists("nvidia-smi");
        let has_supergfxctl = cmd_exists("supergfxctl");
        let has_envycontrol = cmd_exists("envycontrol");

        let (gpu_name, driver_version) = if has_nvidia_smi {
            query_nvidia_info().unwrap_or_else(|| ("NVIDIA GPU".into(), "unknown".into()))
        } else {
            ("Integrated / DRM GPU".into(), "kernel-drm".into())
        };

        Self {
            has_nvidia_smi,
            has_supergfxctl,
            has_envycontrol,
            gpu_name,
            driver_version,
        }
    }

    pub fn mux_backend(&self) -> &'static str {
        if self.has_supergfxctl {
            "supergfxctl"
        } else if self.has_envycontrol {
            "envycontrol"
        } else {
            "none"
        }
    }

    pub fn supports_mux(&self) -> bool {
        self.has_supergfxctl || self.has_envycontrol
    }

    pub fn sample_telemetry(&self) -> Option<GpuTelemetrySample> {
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
        Some(GpuTelemetrySample {
            temp_c: parts[0].parse().unwrap_or(0.0),
            load_pct: parts[1].parse().unwrap_or(0.0),
            power_w: parts[2].parse().unwrap_or(0.0),
            clock_mhz: parts[3].parse().unwrap_or(0),
            vram_used_mb: parts[4].parse().unwrap_or(0),
            vram_total_mb: parts[5].parse().unwrap_or(0),
        })
    }

    pub fn status(&self) -> GpuStatus {
        let current_mode = self.detect_current_mode();
        let supported_modes = if self.supports_mux() {
            vec![GpuMuxMode::Hybrid, GpuMuxMode::Dedicated, GpuMuxMode::Integrated]
        } else {
            vec![current_mode]
        };
        GpuStatus {
            name: self.gpu_name.clone(),
            driver: self.driver_version.clone(),
            current_mode,
            pending_mode: None,
            reboot_required: false,
            mux_backend: self.mux_backend().to_string(),
            supported_modes,
        }
    }

    pub fn set_mux_mode(&self, mode: GpuMuxMode) -> HalResult<GpuStatus> {
        if self.has_supergfxctl {
            let arg = match mode {
                GpuMuxMode::Hybrid => "Hybrid",
                GpuMuxMode::Dedicated => "AsusMuxDgpu",
                GpuMuxMode::Integrated => "Integrated",
            };
            let st = Command::new("supergfxctl")
                .args(["-m", arg])
                .status()
                .map_err(|e| HalError::Io(format!("supergfxctl: {e}")))?;
            if !st.success() {
                return Err(HalError::Io("supergfxctl failed to switch mode".into()));
            }
            let mut status = self.status();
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
                .map_err(|e| HalError::Io(format!("envycontrol: {e}")))?;
            if !st.success() {
                return Err(HalError::Io("envycontrol failed to switch mode".into()));
            }
            let mut status = self.status();
            status.pending_mode = Some(mode);
            status.reboot_required = true;
            return Ok(status);
        }

        Err(HalError::Unsupported(
            "Neither supergfxctl nor envycontrol is installed".into(),
        ))
    }

    fn detect_current_mode(&self) -> GpuMuxMode {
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
