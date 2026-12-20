use std::fs;
use std::path::{Path, PathBuf};

use omend_ipc::{LightingConfig, RgbEffect};

use super::{HalError, HalResult};

const HP_WMI_RGB_DIR: &str = "/sys/devices/platform/hp-wmi/rgb_zones";

pub struct RgbAndKeyHal {
    pub zone_paths: Vec<PathBuf>,
    pub kbd_led_path: Option<PathBuf>,
    pub omen_key_device: Option<String>,
}

impl RgbAndKeyHal {
    pub fn probe() -> Self {
        let mut zone_paths = Vec::new();
        for idx in 0..4 {
            let p = PathBuf::from(format!("{HP_WMI_RGB_DIR}/zone0{idx}"));
            if p.exists() {
                zone_paths.push(p);
            }
        }

        let kbd_led_path = fs::read_dir("/sys/class/leds")
            .ok()
            .and_then(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .find(|p| {
                        let n = p.file_name().unwrap_or_default().to_string_lossy();
                        n.contains("kbd_backlight") || n.contains("hp") && n.contains("rgb")
                    })
            });

        let omen_key_device = probe_omen_evdev();

        Self {
            zone_paths,
            kbd_led_path,
            omen_key_device,
        }
    }

    pub fn supports_rgb(&self) -> bool {
        !self.zone_paths.is_empty() || self.kbd_led_path.is_some()
    }

    pub fn backend_name(&self) -> &'static str {
        if !self.zone_paths.is_empty() {
            "hp-wmi-rgb-zones"
        } else if self.kbd_led_path.is_some() {
            "sysfs-kbd-led"
        } else {
            "none"
        }
    }

    pub fn apply(&self, cfg: &LightingConfig) -> HalResult<()> {
        if !self.supports_rgb() {
            return Err(HalError::Unsupported(
                "No HP WMI 4-zone RGB or sysfs keyboard LED node detected".into(),
            ));
        }

        if !self.zone_paths.is_empty() {
            let scale = if !cfg.enabled || cfg.effect == RgbEffect::Off {
                0.0
            } else {
                cfg.brightness_pct.min(100) as f32 / 100.0
            };
            for (idx, path) in self.zone_paths.iter().enumerate() {
                let c = cfg.zones[idx.min(3)];
                let r = (c.r as f32 * scale).round() as u8;
                let g = (c.g as f32 * scale).round() as u8;
                let b = (c.b as f32 * scale).round() as u8;
                let hex = format!("{r:02X}{g:02X}{b:02X}");
                fs::write(path, hex)
                    .map_err(|e| HalError::Io(format!("write {}: {e}", path.display())))?;
            }
            return Ok(());
        }

        if let Some(led) = &self.kbd_led_path {
            let max_b: u32 = fs::read_to_string(led.join("max_brightness"))
                .ok()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(255);
            let target = if !cfg.enabled || cfg.effect == RgbEffect::Off {
                0
            } else {
                ((cfg.brightness_pct.min(100) as f32 / 100.0) * max_b as f32).round() as u32
            };
            fs::write(led.join("brightness"), format!("{target}\n"))
                .map_err(|e| HalError::Io(format!("write kbd brightness: {e}")))?;
        }

        Ok(())
    }
}

fn probe_omen_evdev() -> Option<String> {
    let entries = fs::read_dir("/sys/class/input").ok()?;
    for entry in entries.flatten() {
        let name_path = entry.path().join("device/name");
        if !Path::new(&name_path).exists() {
            continue;
        }
        let Ok(name) = fs::read_to_string(&name_path) else {
            continue;
        };
        let trimmed = name.trim();
        let lower = trimmed.to_lowercase();
        if lower.contains("hp wmi") || lower.contains("hpqbevnt") || lower.contains("omen") {
            let ev = entry.file_name().to_string_lossy().to_string();
            if ev.starts_with("event") {
                return Some(format!("/dev/input/{ev} ({trimmed})"));
            }
        }
    }
    None
}
