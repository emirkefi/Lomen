use std::fs;
use std::path::Path;
use std::process::Command;

use omend_ipc::PerformanceProfile;

use super::{HalError, HalResult};

const PLATFORM_PROFILE_PATH: &str = "/sys/firmware/acpi/platform_profile";
const PLATFORM_PROFILE_CHOICES_PATH: &str = "/sys/firmware/acpi/platform_profile_choices";

pub struct PlatformProfileHal {
    pub supported: bool,
    pub path: Option<String>,
    pub choices: Vec<String>,
    pub ppd_active: bool,
}

impl PlatformProfileHal {
    pub fn probe() -> Self {
        let supported = Path::new(PLATFORM_PROFILE_PATH).exists();
        let choices = fs::read_to_string(PLATFORM_PROFILE_CHOICES_PATH)
            .map(|s| s.split_whitespace().map(|c| c.to_string()).collect())
            .unwrap_or_default();

        // Check if power-profiles-daemon is running so we can warn/coexist cleanly.
        let ppd_active = Command::new("systemctl")
            .args(["is-active", "--quiet", "power-profiles-daemon.service"])
            .status()
            .map(|st| st.success())
            .unwrap_or(false);

        Self {
            supported,
            path: supported.then(|| PLATFORM_PROFILE_PATH.to_string()),
            choices,
            ppd_active,
        }
    }

    pub fn read(&self) -> HalResult<PerformanceProfile> {
        if !self.supported {
            return Err(HalError::Unsupported(
                "/sys/firmware/acpi/platform_profile not exposed by kernel/hp-wmi".into(),
            ));
        }
        let raw = fs::read_to_string(PLATFORM_PROFILE_PATH)
            .map_err(|e| HalError::Io(format!("read platform_profile: {e}")))?;
        Ok(PerformanceProfile::from_acpi_str(&raw).unwrap_or(PerformanceProfile::Balanced))
    }

    pub fn write(&self, profile: PerformanceProfile) -> HalResult<PerformanceProfile> {
        if !self.supported {
            return Err(HalError::Unsupported(
                "/sys/firmware/acpi/platform_profile not exposed".into(),
            ));
        }
        // If power-profiles-daemon is active, prefer `powerprofilesctl` to stay in sync with GNOME/KDE,
        // falling back to direct sysfs write.
        if self.ppd_active {
            let ppd_name = match profile {
                PerformanceProfile::Eco => "power-saver",
                PerformanceProfile::Balanced => "balanced",
                PerformanceProfile::Performance => "performance",
            };
            if let Ok(status) = Command::new("powerprofilesctl")
                .args(["set", ppd_name])
                .status()
            {
                if status.success() {
                    return Ok(profile);
                }
            }
        }

        let target = self.resolve_acpi_choice(profile);
        fs::write(PLATFORM_PROFILE_PATH, format!("{target}\n"))
            .map_err(|e| HalError::Io(format!("write platform_profile ({target}): {e}")))?;
        Ok(profile)
    }

    fn resolve_acpi_choice(&self, profile: PerformanceProfile) -> &str {
        let preferred = profile.as_acpi_str();
        if self.choices.iter().any(|c| c == preferred) {
            return preferred;
        }
        // HP OMEN boards sometimes expose `quiet` or `cool` instead of `low-power`
        if profile == PerformanceProfile::Eco {
            for alt in ["quiet", "cool", "low-power"] {
                if self.choices.iter().any(|c| c == alt) {
                    return alt;
                }
            }
        }
        preferred
    }
}
