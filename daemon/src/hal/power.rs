use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use omend_ipc::PowerConfig;

use super::{HalError, HalResult};

const INTEL_RAPL_DIR: &str = "/sys/class/powercap/intel-rapl:0";

pub struct PowerHal {
    pub rapl_dir: Option<PathBuf>,
    pub has_ryzenadj: bool,
    pub battery_limit_path: Option<PathBuf>,
    pub battery_capacity_path: Option<PathBuf>,
    pub ac_online_path: Option<PathBuf>,
}

impl PowerHal {
    pub fn probe() -> Self {
        let rapl_dir = Path::new(INTEL_RAPL_DIR)
            .exists()
            .then(|| PathBuf::from(INTEL_RAPL_DIR));

        let has_ryzenadj = Command::new("which")
            .arg("ryzenadj")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);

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

        Self {
            rapl_dir,
            has_ryzenadj,
            battery_limit_path,
            battery_capacity_path,
            ac_online_path,
        }
    }

    pub fn supports_tdp(&self) -> bool {
        self.rapl_dir.is_some() || self.has_ryzenadj
    }

    pub fn supports_battery_limit(&self) -> bool {
        self.battery_limit_path.is_some()
    }

    pub fn read_battery(&self) -> (u8, bool) {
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

    pub fn read_config(&self) -> PowerConfig {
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

        PowerConfig {
            cpu_pl1_watts: pl1,
            cpu_pl2_watts: pl2.max(pl1),
            min_watts: 15,
            max_watts: 115,
            battery_charge_limit_enabled: bat_enabled,
            battery_charge_limit_pct: bat_pct,
            backend,
        }
    }

    pub fn set_tdp(&self, pl1_watts: u32, pl2_watts: u32) -> HalResult<PowerConfig> {
        if pl1_watts < 10 || pl2_watts > 150 || pl1_watts > pl2_watts {
            return Err(HalError::InvalidParam(
                "Invalid TDP range (require 10 <= PL1 <= PL2 <= 150)".into(),
            ));
        }

        if let Some(dir) = &self.rapl_dir {
            let pl1_uw = (pl1_watts as u64) * 1_000_000;
            let pl2_uw = (pl2_watts as u64) * 1_000_000;
            fs::write(dir.join("constraint_0_power_limit_uw"), format!("{pl1_uw}\n"))
                .map_err(|e| HalError::Io(format!("write RAPL PL1: {e}")))?;
            let pl2_path = dir.join("constraint_1_power_limit_uw");
            if pl2_path.exists() {
                let _ = fs::write(pl2_path, format!("{pl2_uw}\n"));
            }
            return Ok(self.read_config());
        }

        if self.has_ryzenadj {
            let pl1_mw = (pl1_watts * 1000).to_string();
            let pl2_mw = (pl2_watts * 1000).to_string();
            let status = Command::new("ryzenadj")
                .args(["--stapm-limit", &pl1_mw, "--fast-limit", &pl2_mw])
                .status()
                .map_err(|e| HalError::Io(format!("spawn ryzenadj: {e}")))?;
            if !status.success() {
                return Err(HalError::Io("ryzenadj exited with non-zero status".into()));
            }
            let mut cfg = self.read_config();
            cfg.cpu_pl1_watts = pl1_watts;
            cfg.cpu_pl2_watts = pl2_watts;
            return Ok(cfg);
        }

        Err(HalError::Unsupported(
            "Neither Intel RAPL nor ryzenadj detected".into(),
        ))
    }

    pub fn set_battery_limit(&self, enabled: bool, limit_pct: u8) -> HalResult<PowerConfig> {
        let Some(path) = &self.battery_limit_path else {
            return Err(HalError::Unsupported(
                "charge_control_end_threshold not exposed by kernel battery driver".into(),
            ));
        };
        let target = if enabled { limit_pct.clamp(60, 95) } else { 100 };
        fs::write(path, format!("{target}\n"))
            .map_err(|e| HalError::Io(format!("write battery limit: {e}")))?;
        Ok(self.read_config())
    }
}

fn read_u64(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}
