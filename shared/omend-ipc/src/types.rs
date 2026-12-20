use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Performance / ACPI platform profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceProfile {
    Eco,
    Balanced,
    Performance,
}

impl PerformanceProfile {
    pub fn as_acpi_str(self) -> &'static str {
        match self {
            Self::Eco => "low-power",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
        }
    }

    pub fn from_acpi_str(s: &str) -> Option<Self> {
        match s.trim() {
            "low-power" | "quiet" | "cool" => Some(Self::Eco),
            "balanced" => Some(Self::Balanced),
            "performance" => Some(Self::Performance),
            _ => None,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Eco => Self::Balanced,
            Self::Balanced => Self::Performance,
            Self::Performance => Self::Eco,
        }
    }
}

/// Fan control mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FanMode {
    /// BIOS / EC automatic fan control.
    Auto,
    /// Full-speed cooling override (100% PWM).
    Max,
    /// Fixed manual duty cycle percentages.
    Manual,
    /// Daemon-managed multi-point temperature-to-duty curve.
    Curve,
}

/// Single control point on a fan curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FanCurvePoint {
    /// Temperature threshold in °C (30..=95).
    pub temp_c: u8,
    /// Target fan speed duty cycle in percent (0..=100).
    pub duty_pct: u8,
}

/// Multi-point fan curve with hysteresis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FanCurve {
    pub points: Vec<FanCurvePoint>,
    /// Hysteresis band in °C to prevent rapid oscillation when cooling down.
    pub hysteresis_c: u8,
}

impl FanCurve {
    /// Evaluate target duty cycle (%) for a given temperature using linear interpolation.
    pub fn evaluate(&self, temp_c: f32) -> u8 {
        if self.points.is_empty() {
            return 50;
        }
        let mut sorted = self.points.clone();
        sorted.sort_by_key(|p| p.temp_c);

        if temp_c <= sorted[0].temp_c as f32 {
            return sorted[0].duty_pct.min(100);
        }
        let last = sorted[sorted.len() - 1];
        if temp_c >= last.temp_c as f32 {
            return last.duty_pct.min(100);
        }
        for win in sorted.windows(2) {
            let a = win[0];
            let b = win[1];
            if temp_c >= a.temp_c as f32 && temp_c <= b.temp_c as f32 {
                let span = (b.temp_c - a.temp_c).max(1) as f32;
                let t = (temp_c - a.temp_c as f32) / span;
                let duty = a.duty_pct as f32 + t * (b.duty_pct as f32 - a.duty_pct as f32);
                return duty.round().clamp(0.0, 100.0) as u8;
            }
        }
        last.duty_pct.min(100)
    }
}

/// Full fan configuration persisted by `omend`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FanConfig {
    pub mode: FanMode,
    pub manual_cpu_pct: u8,
    pub manual_gpu_pct: u8,
    pub cpu_curve: FanCurve,
    pub gpu_curve: FanCurve,
}

impl Default for FanConfig {
    fn default() -> Self {
        Self {
            mode: FanMode::Auto,
            manual_cpu_pct: 55,
            manual_gpu_pct: 55,
            cpu_curve: FanCurve {
                points: vec![
                    FanCurvePoint { temp_c: 40, duty_pct: 25 },
                    FanCurvePoint { temp_c: 55, duty_pct: 40 },
                    FanCurvePoint { temp_c: 70, duty_pct: 65 },
                    FanCurvePoint { temp_c: 82, duty_pct: 85 },
                    FanCurvePoint { temp_c: 90, duty_pct: 100 },
                ],
                hysteresis_c: 3,
            },
            gpu_curve: FanCurve {
                points: vec![
                    FanCurvePoint { temp_c: 40, duty_pct: 20 },
                    FanCurvePoint { temp_c: 55, duty_pct: 40 },
                    FanCurvePoint { temp_c: 68, duty_pct: 65 },
                    FanCurvePoint { temp_c: 78, duty_pct: 85 },
                    FanCurvePoint { temp_c: 86, duty_pct: 100 },
                ],
                hysteresis_c: 3,
            },
        }
    }
}

/// CPU TDP power configuration (Intel RAPL PL1/PL2 or AMD RyzenAdj).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerConfig {
    /// Sustained power limit (PL1 / STAPM) in Watts.
    pub cpu_pl1_watts: u32,
    /// Short-term boost power limit (PL2 / Fast) in Watts.
    pub cpu_pl2_watts: u32,
    /// Minimum allowed watts for UI sliders.
    pub min_watts: u32,
    /// Maximum allowed watts for UI sliders.
    pub max_watts: u32,
    /// Battery charge conservation mode (e.g., cap at 80%).
    pub battery_charge_limit_enabled: bool,
    pub battery_charge_limit_pct: u8,
    /// Backend name (`intel-rapl`, `ryzenadj`, `mock`, `unsupported`).
    pub backend: String,
}

/// Graphics / MUX switch mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuMuxMode {
    Hybrid,
    Dedicated,
    Integrated,
}

/// GPU status & MUX control metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuStatus {
    pub name: String,
    pub driver: String,
    pub current_mode: GpuMuxMode,
    pub pending_mode: Option<GpuMuxMode>,
    pub reboot_required: bool,
    /// Detected switching backend (`supergfxctl`, `envycontrol`, `mock`, `none`).
    pub mux_backend: String,
    pub supported_modes: Vec<GpuMuxMode>,
}

/// Keyboard RGB animation effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RgbEffect {
    Static,
    Breathing,
    Wave,
    Off,
}

/// 8-bit RGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Keyboard lighting configuration (4-zone HP OMEN standard).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightingConfig {
    pub enabled: bool,
    pub effect: RgbEffect,
    /// Brightness percentage (0..=100).
    pub brightness_pct: u8,
    /// Effect speed percentage (0..=100).
    pub speed_pct: u8,
    /// 4 keyboard zones: [Left, Middle, Right, WASD].
    pub zones: [RgbColor; 4],
}

impl Default for LightingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            effect: RgbEffect::Static,
            brightness_pct: 80,
            speed_pct: 50,
            zones: [
                RgbColor::new(225, 29, 72),  // OMEN Crimson
                RgbColor::new(244, 63, 94),  // Rose
                RgbColor::new(14, 165, 233), // Cyan
                RgbColor::new(255, 255, 255), // WASD highlight
            ],
        }
    }
}

/// Action triggered when the dedicated OMEN hardware key is pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OmenKeyAction {
    ToggleWindow,
    CycleProfile,
    ToggleMaxFan,
    Disabled,
}

/// Watchdog safety state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchdogState {
    Healthy,
    /// Over-temp (>= 92°C sustained) or stalled fan detected — forcing max/auto safety override.
    SafetyOverride { reason: String },
}

/// Real-time telemetry frame pushed at 500–1000ms intervals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryFrame {
    pub timestamp: DateTime<Utc>,
    pub cpu_temp_c: f32,
    pub cpu_load_pct: f32,
    pub cpu_power_w: f32,
    pub cpu_freq_mhz: u32,
    pub gpu_temp_c: f32,
    pub gpu_load_pct: f32,
    pub gpu_power_w: f32,
    pub gpu_clock_mhz: u32,
    pub gpu_vram_used_mb: u32,
    pub gpu_vram_total_mb: u32,
    pub fan_cpu_rpm: u32,
    pub fan_gpu_rpm: u32,
    pub fan_cpu_duty_pct: u8,
    pub fan_gpu_duty_pct: u8,
    pub system_power_w: f32,
    pub battery_pct: u8,
    pub ac_connected: bool,
    pub profile: PerformanceProfile,
    pub fan_mode: FanMode,
    pub watchdog: WatchdogState,
}

/// Capability manifest probed by `omend` on startup.
/// The GUI uses this to gracefully hide or disable unsupported features per board ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityManifest {
    pub mock_mode: bool,
    pub platform_profile: bool,
    pub fan_rpm_read: bool,
    pub fan_manual_control: bool,
    pub fan_curve_control: bool,
    pub cpu_tdp_control: bool,
    pub gpu_telemetry: bool,
    pub gpu_mux_switch: bool,
    pub battery_charge_limit: bool,
    pub keyboard_rgb: bool,
    pub keyboard_rgb_zones: u8,
    pub omen_key_listener: bool,
}

/// Detected hwmon node info for diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HwmonNodeInfo {
    pub path: String,
    pub name: String,
    pub sensors: Vec<String>,
}

/// Comprehensive hardware & daemon diagnostics ("Nerd Mode").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub daemon_version: String,
    pub protocol_version: String,
    pub mock_mode: bool,
    pub board_vendor: String,
    pub board_name: String,
    pub product_name: String,
    pub kernel_version: String,
    pub hp_wmi_loaded: bool,
    pub power_profiles_daemon_active: bool,
    pub platform_profile_path: Option<String>,
    pub available_platform_profiles: Vec<String>,
    pub hwmon_nodes: Vec<HwmonNodeInfo>,
    pub rapl_path: Option<String>,
    pub gpu_backend: String,
    pub rgb_backend: String,
    pub omen_key_device: Option<String>,
    pub capabilities: CapabilityManifest,
    pub warnings: Vec<String>,
}

/// Structured log entry exposed to Diagnostics ("Nerd Mode").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonLogEntry {
    pub timestamp: DateTime<Utc>,
    pub level: String,
    pub target: String,
    pub message: String,
}

/// Ping response metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PingResponse {
    pub ok: bool,
    pub daemon_version: String,
    pub protocol_version: String,
    pub uptime_secs: u64,
    pub mock_mode: bool,
}
