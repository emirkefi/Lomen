use std::fs;
use std::path::{Path, PathBuf};

use omend_ipc::{FanConfig, LightingConfig, OmenKeyAction, PerformanceProfile};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

/// Persisted daemon state saved to `/var/lib/omend/config.json` (or mock path).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonConfig {
    pub profile: PerformanceProfile,
    pub fan: FanConfig,
    pub cpu_pl1_watts: Option<u32>,
    pub cpu_pl2_watts: Option<u32>,
    pub battery_charge_limit_enabled: bool,
    pub battery_charge_limit_pct: u8,
    pub lighting: LightingConfig,
    pub omen_key_action: OmenKeyAction,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            profile: PerformanceProfile::Balanced,
            fan: FanConfig::default(),
            cpu_pl1_watts: None,
            cpu_pl2_watts: None,
            battery_charge_limit_enabled: false,
            battery_charge_limit_pct: 80,
            lighting: LightingConfig::default(),
            omen_key_action: OmenKeyAction::ToggleWindow,
        }
    }
}

pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn load(&self) -> DaemonConfig {
        if !self.path.exists() {
            return DaemonConfig::default();
        }
        match fs::read_to_string(&self.path) {
            Ok(raw) => match serde_json::from_str(&raw) {
                Ok(cfg) => {
                    info!(path = %self.path.display(), "Loaded persisted omend config");
                    cfg
                }
                Err(err) => {
                    warn!(error = %err, "Corrupt config file, falling back to defaults");
                    DaemonConfig::default()
                }
            },
            Err(err) => {
                warn!(error = %err, "Failed reading config file, falling back to defaults");
                DaemonConfig::default()
            }
        }
    }

    pub fn save(&self, cfg: &DaemonConfig) {
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        match serde_json::to_string_pretty(cfg) {
            Ok(json) => {
                if let Err(err) = fs::write(&self.path, json) {
                    warn!(path = %self.path.display(), error = %err, "Failed to persist config");
                }
            }
            Err(err) => warn!(error = %err, "Failed to serialize config"),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}
