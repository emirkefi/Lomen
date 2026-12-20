//! Frozen JSON-RPC 2.0 protocol contract for Lomen (`lomend` <-> GUI / CLI).
//!
//! Transport: NDJSON over Unix domain socket (`/run/lomend.sock` on Linux) or
//! Named Pipe (`\\.\pipe\lomend` on Windows).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PROTOCOL_VERSION: &str = "2.0.0";
pub const LINUX_DEFAULT_SOCKET: &str = "/run/lomend.sock";
pub const WINDOWS_DEFAULT_PIPE: &str = r"\\.\pipe\lomend";
pub const SOCKET_ENV_VAR: &str = "LOMEND_SOCKET";

pub mod methods {
    pub const SYSTEM_GET_CAPABILITIES: &str = "system.get_capabilities";
    pub const SYSTEM_DOCTOR: &str = "system.doctor";
    pub const SYSTEM_PING: &str = "system.ping";

    pub const TELEMETRY_SUBSCRIBE: &str = "telemetry.subscribe";
    pub const TELEMETRY_UNSUBSCRIBE: &str = "telemetry.unsubscribe";
    pub const TELEMETRY_GET_HISTORY: &str = "telemetry.get_history";

    pub const CONTROL_SET_PROFILE: &str = "control.set_profile";
    pub const CONTROL_SET_FAN_CURVE: &str = "control.set_fan_curve";
    pub const CONTROL_SET_CPU_TDP: &str = "control.set_cpu_tdp";
    pub const CONTROL_SET_BATTERY_LIMIT: &str = "control.set_battery_limit";
    pub const CONTROL_SET_GPU_MUX: &str = "control.set_gpu_mux";
    pub const CONTROL_SET_RGB: &str = "control.set_rgb";

    pub const PROFILE_REGISTER_GAME: &str = "profile.register_game";
    pub const LOGS_RECENT: &str = "logs.recent";

    // Push notifications
    pub const NOTIFY_TELEMETRY: &str = "telemetry.update";
    pub const NOTIFY_WATCHDOG: &str = "watchdog.alert";
    pub const NOTIFY_HOTKEY: &str = "hotkey.pressed";
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcRequest {
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

impl RpcRequest {
    pub fn new(id: u64, method: impl Into<String>, params: Value) -> Self {
        Self { jsonrpc: "2.0".into(), id, method: method.into(), params }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    pub const PARSE_ERROR: i32 = -32700;
    pub const METHOD_NOT_FOUND: i32 = -32601;
    pub const INVALID_PARAMS: i32 = -32602;
    pub const UNSUPPORTED: i32 = -32001;
    pub const HARDWARE_ERROR: i32 = -32002;
    pub const WATCHDOG_LOCKED: i32 = -32003;

    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), data: None }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcResponse {
    pub jsonrpc: String,
    pub id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl RpcResponse {
    pub fn ok(id: u64, result: Value) -> Self {
        Self { jsonrpc: "2.0".into(), id, result: Some(result), error: None }
    }
    pub fn err(id: u64, error: RpcError) -> Self {
        Self { jsonrpc: "2.0".into(), id, result: None, error: Some(error) }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcNotification {
    pub jsonrpc: String,
    pub method: String,
    pub params: Value,
}

impl RpcNotification {
    pub fn new(method: impl Into<String>, params: Value) -> Self {
        Self { jsonrpc: "2.0".into(), method: method.into(), params }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceProfile {
    Eco,
    Balanced,
    Performance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FanMode {
    Auto,
    Max,
    Manual,
    Curve,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FanCurvePoint {
    pub temp_c: u8,
    pub duty_pct: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FanCurve {
    pub points: Vec<FanCurvePoint>,
    pub hysteresis_c: u8,
}

impl FanCurve {
    pub fn evaluate(&self, temp_c: f32) -> u8 {
        if self.points.is_empty() {
            return 50;
        }
        let mut pts = self.points.clone();
        pts.sort_by_key(|p| p.temp_c);
        if temp_c <= pts[0].temp_c as f32 {
            return pts[0].duty_pct.min(100);
        }
        let last = pts[pts.len() - 1];
        if temp_c >= last.temp_c as f32 {
            return last.duty_pct.min(100);
        }
        for w in pts.windows(2) {
            if temp_c >= w[0].temp_c as f32 && temp_c <= w[1].temp_c as f32 {
                let span = (w[1].temp_c - w[0].temp_c).max(1) as f32;
                let t = (temp_c - w[0].temp_c as f32) / span;
                return (w[0].duty_pct as f32 + t * (w[1].duty_pct as f32 - w[0].duty_pct as f32))
                    .round()
                    .clamp(0.0, 100.0) as u8;
            }
        }
        last.duty_pct.min(100)
    }
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BottleneckFlag {
    ThermalThrottle,
    PowerLimit,
    VramLimit,
    FanStall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuMuxMode {
    Hybrid,
    Dedicated,
    Integrated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RgbEffect {
    Static,
    Breathing,
    Wave,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightingConfig {
    pub enabled: bool,
    pub effect: RgbEffect,
    pub brightness_pct: u8,
    pub speed_pct: u8,
    pub zones: Vec<RgbColor>,
}

impl Default for LightingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            effect: RgbEffect::Static,
            brightness_pct: 80,
            speed_pct: 50,
            zones: vec![
                RgbColor { r: 225, g: 29, b: 72 },
                RgbColor { r: 244, g: 63, b: 94 },
                RgbColor { r: 14, g: 165, b: 233 },
                RgbColor { r: 255, g: 255, b: 255 },
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameProfileRule {
    pub id: String,
    pub executable: String,
    pub profile: PerformanceProfile,
    pub fan_mode: Option<FanMode>,
    pub cpu_pl1_watts: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchdogState {
    Healthy,
    SafetyOverride { reason: String },
}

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
    pub bottlenecks: Vec<BottleneckFlag>,
    pub watchdog: WatchdogState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityManifest {
    pub mock_mode: bool,
    pub os: String,
    pub active_adapters: Vec<String>,
    pub supported_profiles: Vec<PerformanceProfile>,
    pub fan_rpm_read: bool,
    pub fan_manual_control: bool,
    pub fan_curve_control: bool,
    pub cpu_tdp_control: bool,
    pub cpu_tdp_min_w: u32,
    pub cpu_tdp_max_w: u32,
    pub gpu_telemetry: bool,
    pub gpu_mux_modes: Vec<GpuMuxMode>,
    pub battery_charge_limit: bool,
    pub rgb_zones: u8,
    pub rgb_effects: Vec<RgbEffect>,
    pub game_profiles: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerConfig {
    pub cpu_pl1_watts: u32,
    pub cpu_pl2_watts: u32,
    pub min_watts: u32,
    pub max_watts: u32,
    pub battery_charge_limit_enabled: bool,
    pub battery_charge_limit_pct: u8,
    pub backend: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuStatus {
    pub name: String,
    pub driver: String,
    pub current_mode: GpuMuxMode,
    pub pending_mode: Option<GpuMuxMode>,
    pub reboot_required: bool,
    pub mux_backend: String,
    pub supported_modes: Vec<GpuMuxMode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub daemon_version: String,
    pub protocol_version: String,
    pub os: String,
    pub kernel_or_build: String,
    pub board_vendor: String,
    pub board_name: String,
    pub product_name: String,
    pub active_adapters: Vec<String>,
    pub capabilities: CapabilityManifest,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonLogEntry {
    pub timestamp: DateTime<Utc>,
    pub level: String,
    pub target: String,
    pub message: String,
}

// --- Typed RPC parameter structs ---

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetrySubscribeParams {
    #[serde(default)]
    pub interval_ms: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryGetHistoryParams {
    #[serde(default)]
    pub seconds: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlSetProfileParams {
    pub profile: PerformanceProfile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlSetFanCurveParams {
    pub config: FanConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlSetCpuTdpParams {
    pub pl1_watts: u32,
    #[serde(default)]
    pub pl2_watts: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlSetBatteryLimitParams {
    pub enabled: bool,
    pub limit_pct: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlSetGpuMuxParams {
    pub mode: GpuMuxMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlSetRgbParams {
    pub config: LightingConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileRegisterGameParams {
    pub rule: GameProfileRule,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogsRecentParams {
    #[serde(default)]
    pub limit: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fan_curve_interpolation_and_clamping() {
        let curve = FanCurve {
            points: vec![
                FanCurvePoint { temp_c: 40, duty_pct: 20 },
                FanCurvePoint { temp_c: 80, duty_pct: 100 },
            ],
            hysteresis_c: 3,
        };
        assert_eq!(curve.evaluate(30.0), 20);
        assert_eq!(curve.evaluate(60.0), 60);
        assert_eq!(curve.evaluate(95.0), 100);
    }

    #[test]
    fn rpc_roundtrip_all_param_structs() {
        let req = RpcRequest::new(
            1,
            methods::CONTROL_SET_PROFILE,
            serde_json::to_value(ControlSetProfileParams {
                profile: PerformanceProfile::Performance,
            })
            .unwrap(),
        );
        let raw = serde_json::to_string(&req).unwrap();
        let decoded: RpcRequest = serde_json::from_str(&raw).unwrap();
        assert_eq!(decoded.method, "control.set_profile");
        let p: ControlSetProfileParams = serde_json::from_value(decoded.params).unwrap();
        assert_eq!(p.profile, PerformanceProfile::Performance);

        let tdp: ControlSetCpuTdpParams =
            serde_json::from_value(json!({"pl1_watts": 45, "pl2_watts": 65})).unwrap();
        assert_eq!(tdp.pl1_watts, 45);
        assert_eq!(tdp.pl2_watts, Some(65));

        let bat: ControlSetBatteryLimitParams =
            serde_json::from_value(json!({"enabled": true, "limit_pct": 80})).unwrap();
        assert!(bat.enabled);
        assert_eq!(bat.limit_pct, 80);

        let mux: ControlSetGpuMuxParams =
            serde_json::from_value(json!({"mode": "dedicated"})).unwrap();
        assert_eq!(mux.mode, GpuMuxMode::Dedicated);

        let fan = ControlSetFanCurveParams { config: FanConfig::default() };
        let fan_val = serde_json::to_value(&fan).unwrap();
        assert_eq!(serde_json::from_value::<ControlSetFanCurveParams>(fan_val).unwrap(), fan);

        let rgb = ControlSetRgbParams { config: LightingConfig::default() };
        let rgb_val = serde_json::to_value(&rgb).unwrap();
        assert_eq!(serde_json::from_value::<ControlSetRgbParams>(rgb_val).unwrap(), rgb);

        let game = ProfileRegisterGameParams {
            rule: GameProfileRule {
                id: "cp2077".into(),
                executable: "Cyberpunk2077.exe".into(),
                profile: PerformanceProfile::Performance,
                fan_mode: Some(FanMode::Curve),
                cpu_pl1_watts: Some(55),
            },
        };
        let game_val = serde_json::to_value(&game).unwrap();
        assert_eq!(serde_json::from_value::<ProfileRegisterGameParams>(game_val).unwrap(), game);

        let sub: TelemetrySubscribeParams = serde_json::from_value(json!({})).unwrap();
        assert_eq!(sub.interval_ms, None);

        let hist: TelemetryGetHistoryParams =
            serde_json::from_value(json!({"seconds": 300})).unwrap();
        assert_eq!(hist.seconds, Some(300));

        let logs: LogsRecentParams = serde_json::from_value(json!({"limit": 50})).unwrap();
        assert_eq!(logs.limit, Some(50));
    }

    #[test]
    fn rpc_response_and_notification_serialization() {
        let ok = RpcResponse::ok(7, json!({"pong": true}));
        let s = serde_json::to_string(&ok).unwrap();
        assert!(s.contains("\"result\""));
        assert!(!s.contains("\"error\""));

        let err = RpcResponse::err(8, RpcError::new(RpcError::UNSUPPORTED, "not supported"));
        let es = serde_json::to_string(&err).unwrap();
        assert!(es.contains("-32001"));
        assert!(!es.contains("\"result\""));

        let note = RpcNotification::new(methods::NOTIFY_TELEMETRY, json!({"cpu_temp_c": 55.0}));
        let ns = serde_json::to_string(&note).unwrap();
        assert!(ns.contains("telemetry.update"));
    }
}
