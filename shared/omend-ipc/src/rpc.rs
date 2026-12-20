use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::types::*;

/// Standard JSON-RPC 2.0 request envelope.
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
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            method: method.into(),
            params,
        }
    }
}

/// Standard JSON-RPC 2.0 error object.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    pub const PARSE_ERROR: i32 = -32700;
    pub const INVALID_REQUEST: i32 = -32600;
    pub const METHOD_NOT_FOUND: i32 = -32601;
    pub const INVALID_PARAMS: i32 = -32602;
    pub const INTERNAL_ERROR: i32 = -32603;
    pub const UNSUPPORTED_FEATURE: i32 = -32001;
    pub const HARDWARE_ERROR: i32 = -32002;
    pub const WATCHDOG_LOCKED: i32 = -32003;

    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }
}

/// Standard JSON-RPC 2.0 response envelope.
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
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: u64, error: RpcError) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            result: None,
            error: Some(error),
        }
    }
}

/// Server-pushed JSON-RPC 2.0 notification (no `id`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcNotification {
    pub jsonrpc: String,
    pub method: String,
    pub params: Value,
}

impl RpcNotification {
    pub fn new(method: impl Into<String>, params: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            method: method.into(),
            params,
        }
    }
}

/// Typed method parameter payloads.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetProfileParams {
    pub profile: PerformanceProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetFanConfigParams {
    pub config: FanConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetTdpParams {
    pub cpu_pl1_watts: u32,
    pub cpu_pl2_watts: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetBatteryLimitParams {
    pub enabled: bool,
    pub limit_pct: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetGpuMuxParams {
    pub mode: GpuMuxMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetLightingParams {
    pub config: LightingConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetOmenKeyActionParams {
    pub action: OmenKeyAction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscribeParams {
    /// Requested telemetry push interval in milliseconds (clamped to 250..=5000).
    #[serde(default = "default_interval_ms")]
    pub interval_ms: u64,
}

fn default_interval_ms() -> u64 {
    500
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentLogsParams {
    #[serde(default = "default_log_limit")]
    pub limit: usize,
}

fn default_log_limit() -> usize {
    100
}

/// Canonical JSON-RPC method names.
pub mod methods {
    pub const SYSTEM_PING: &str = "system.ping";
    pub const SYSTEM_DOCTOR: &str = "system.doctor";
    pub const SYSTEM_CAPABILITIES: &str = "system.capabilities";

    pub const TELEMETRY_SNAPSHOT: &str = "telemetry.snapshot";
    pub const TELEMETRY_SUBSCRIBE: &str = "telemetry.subscribe";
    pub const TELEMETRY_UNSUBSCRIBE: &str = "telemetry.unsubscribe";

    pub const PROFILE_GET: &str = "profile.get";
    pub const PROFILE_SET: &str = "profile.set";

    pub const FAN_GET_CONFIG: &str = "fan.get_config";
    pub const FAN_SET_CONFIG: &str = "fan.set_config";

    pub const POWER_GET_CONFIG: &str = "power.get_config";
    pub const POWER_SET_TDP: &str = "power.set_tdp";
    pub const POWER_SET_BATTERY_LIMIT: &str = "power.set_battery_limit";

    pub const GPU_GET_STATUS: &str = "gpu.get_status";
    pub const GPU_SET_MUX_MODE: &str = "gpu.set_mux_mode";

    pub const LIGHTING_GET_CONFIG: &str = "lighting.get_config";
    pub const LIGHTING_SET_CONFIG: &str = "lighting.set_config";

    pub const OMEN_KEY_GET_ACTION: &str = "omen_key.get_action";
    pub const OMEN_KEY_SET_ACTION: &str = "omen_key.set_action";

    pub const LOGS_RECENT: &str = "logs.recent";

    // Server-push notification methods
    pub const NOTIFY_TELEMETRY: &str = "telemetry.update";
    pub const NOTIFY_OMEN_KEY: &str = "omen.key_pressed";
    pub const NOTIFY_WATCHDOG: &str = "watchdog.alert";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_curve_interpolates_linearly() {
        let curve = FanConfig::default().cpu_curve;
        assert_eq!(curve.evaluate(35.0), 25);
        assert_eq!(curve.evaluate(40.0), 25);
        assert_eq!(curve.evaluate(55.0), 40);
        assert_eq!(curve.evaluate(62.5), 53);
        assert_eq!(curve.evaluate(95.0), 100);
    }

    #[test]
    fn rpc_roundtrip_serialization() {
        let req = RpcRequest::new(1, methods::PROFILE_SET, serde_json::json!({ "profile": "performance" }));
        let raw = serde_json::to_string(&req).unwrap();
        let parsed: RpcRequest = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed.id, 1);
        assert_eq!(parsed.method, "profile.set");
    }
}
