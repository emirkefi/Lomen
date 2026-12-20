//! Cross-platform JSON-RPC 2.0 IPC server state, telemetry loop, and method dispatcher.

#[cfg(unix)]
pub mod unix;
pub mod windows_pipe;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use lomen_protocol::{
    methods, ControlSetBatteryLimitParams, ControlSetCpuTdpParams, ControlSetFanCurveParams,
    ControlSetGpuMuxParams, ControlSetProfileParams, ControlSetRgbParams, FanConfig,
    GameProfileRule, LightingConfig, LogsRecentParams, PerformanceProfile,
    ProfileRegisterGameParams, RpcError, RpcRequest, RpcResponse, TelemetryFrame,
    TelemetryGetHistoryParams, TelemetrySubscribeParams, PROTOCOL_VERSION,
};
use serde_json::{json, Value};
use tokio::sync::{broadcast, watch};
use tracing::{info, warn};

use crate::core::hal::HalError;
use crate::core::registry::AdapterRegistry;
use crate::core::ring_buffer::{LogRing, TelemetryRingBuffer};
use crate::core::watchdog::SafetyWatchdog;

pub struct DaemonState {
    pub registry: Arc<AdapterRegistry>,
    pub watchdog: Arc<SafetyWatchdog>,
    pub telemetry_ring: Arc<TelemetryRingBuffer>,
    pub log_ring: Arc<LogRing>,
    pub game_rules: Arc<Mutex<Vec<GameProfileRule>>>,
    pub telemetry_tx: broadcast::Sender<TelemetryFrame>,
    pub watchdog_tx: broadcast::Sender<String>,
}

impl DaemonState {
    pub fn new(registry: AdapterRegistry) -> Arc<Self> {
        let (telemetry_tx, _) = broadcast::channel(64);
        let (watchdog_tx, _) = broadcast::channel(16);
        let log_ring = Arc::new(LogRing::new(500));
        log_ring.push(
            "INFO",
            "lomend",
            format!(
                "Initialized AdapterRegistry (mock={}, adapters={:?})",
                registry.is_mock(),
                registry.active_adapter_names()
            ),
        );
        Arc::new(Self {
            registry: Arc::new(registry),
            watchdog: Arc::new(SafetyWatchdog::new()),
            telemetry_ring: Arc::new(TelemetryRingBuffer::default()),
            log_ring,
            game_rules: Arc::new(Mutex::new(Vec::new())),
            telemetry_tx,
            watchdog_tx,
        })
    }

    pub fn shutdown_safety_revert(&self) {
        self.watchdog.shutdown_revert(&self.registry);
        self.log_ring.push("INFO", "watchdog", "Shutdown safety revert executed");
    }
}

/// Background 1 Hz telemetry sampler + watchdog evaluator + ring buffer writer.
pub fn spawn_telemetry_loop(state: Arc<DaemonState>, mut shutdown_rx: watch::Receiver<bool>) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                _ = interval.tick() => {
                    match state.registry.read_telemetry() {
                        Ok(mut frame) => {
                            if let Some(reason) = state.watchdog.evaluate(&mut frame, &state.registry) {
                                state.log_ring.push("ERROR", "watchdog", &reason);
                                let _ = state.watchdog_tx.send(reason);
                            }
                            state.telemetry_ring.push(frame.clone());
                            let _ = state.telemetry_tx.send(frame);
                        }
                        Err(err) => {
                            warn!(error = %err, "Failed to sample telemetry");
                        }
                    }
                }
            }
        }
    });
}

fn hal_err_to_rpc(id: u64, err: HalError) -> RpcResponse {
    let code = match err {
        HalError::Unsupported(_) => RpcError::UNSUPPORTED,
        HalError::InvalidParam(_) => RpcError::INVALID_PARAMS,
        HalError::Hardware(_) => RpcError::HARDWARE_ERROR,
    };
    RpcResponse::err(id, RpcError::new(code, err.to_string()))
}

fn ok_json<T: serde::Serialize>(id: u64, val: &T) -> RpcResponse {
    match serde_json::to_value(val) {
        Ok(v) => RpcResponse::ok(id, v),
        Err(e) => RpcResponse::err(id, RpcError::new(RpcError::HARDWARE_ERROR, e.to_string())),
    }
}

/// Dispatch a single JSON-RPC 2.0 request.
pub fn handle_rpc_request(
    req: RpcRequest,
    state: &Arc<DaemonState>,
    subscribed: &mut bool,
) -> RpcResponse {
    let id = req.id;
    match req.method.as_str() {
        methods::SYSTEM_PING => RpcResponse::ok(
            id,
            json!({
                "pong": true,
                "protocol_version": PROTOCOL_VERSION,
                "daemon_version": env!("CARGO_PKG_VERSION"),
            }),
        ),

        methods::SYSTEM_GET_CAPABILITIES => ok_json(id, &state.registry.capabilities()),

        methods::SYSTEM_DOCTOR => {
            let mut warnings = Vec::new();
            if state.registry.is_mock() {
                warnings.push("Running in --mock simulation mode".to_string());
            }
            if state.watchdog.is_locked() {
                warnings.push("Safety watchdog is currently active".to_string());
            }
            let report = state.registry.doctor_report(env!("CARGO_PKG_VERSION"), warnings);
            ok_json(id, &report)
        }

        methods::TELEMETRY_SUBSCRIBE => {
            let _params: TelemetrySubscribeParams =
                serde_json::from_value(req.params).unwrap_or_default();
            *subscribed = true;
            RpcResponse::ok(id, json!({ "subscribed": true }))
        }

        methods::TELEMETRY_UNSUBSCRIBE => {
            *subscribed = false;
            RpcResponse::ok(id, json!({ "subscribed": false }))
        }

        methods::TELEMETRY_GET_HISTORY => {
            let params: TelemetryGetHistoryParams =
                serde_json::from_value(req.params).unwrap_or_default();
            let frames = state.telemetry_ring.history(params.seconds);
            ok_json(id, &frames)
        }

        methods::CONTROL_SET_PROFILE => {
            let profile = serde_json::from_value::<ControlSetProfileParams>(req.params.clone())
                .map(|p| p.profile)
                .or_else(|_| serde_json::from_value::<PerformanceProfile>(req.params));
            match profile {
                Ok(p) => match state.registry.set_profile(p) {
                    Ok(()) => {
                        info!(?p, "Performance profile updated");
                        state.log_ring.push("INFO", "control", format!("Set profile to {p:?}"));
                        RpcResponse::ok(id, json!({ "profile": p }))
                    }
                    Err(e) => hal_err_to_rpc(id, e),
                },
                Err(e) => RpcResponse::err(id, RpcError::new(RpcError::INVALID_PARAMS, e.to_string())),
            }
        }

        methods::CONTROL_SET_FAN_CURVE => {
            if state.watchdog.is_locked() {
                return RpcResponse::err(
                    id,
                    RpcError::new(
                        RpcError::WATCHDOG_LOCKED,
                        "Fan control locked by safety watchdog until temperatures recover",
                    ),
                );
            }
            let cfg = serde_json::from_value::<ControlSetFanCurveParams>(req.params.clone())
                .map(|p| p.config)
                .or_else(|_| serde_json::from_value::<FanConfig>(req.params));
            match cfg {
                Ok(c) => match state.registry.set_fan_config(&c) {
                    Ok(()) => {
                        state.log_ring.push("INFO", "control", format!("Updated fan config: {:?}", c.mode));
                        ok_json(id, &c)
                    }
                    Err(e) => hal_err_to_rpc(id, e),
                },
                Err(e) => RpcResponse::err(id, RpcError::new(RpcError::INVALID_PARAMS, e.to_string())),
            }
        }

        methods::CONTROL_SET_CPU_TDP => {
            match serde_json::from_value::<ControlSetCpuTdpParams>(req.params) {
                Ok(p) => match state.registry.set_cpu_tdp(p.pl1_watts, p.pl2_watts) {
                    Ok(power) => {
                        state.log_ring.push(
                            "INFO",
                            "control",
                            format!("Set CPU TDP PL1={}W PL2={:?}W", p.pl1_watts, p.pl2_watts),
                        );
                        ok_json(id, &power)
                    }
                    Err(e) => hal_err_to_rpc(id, e),
                },
                Err(e) => RpcResponse::err(id, RpcError::new(RpcError::INVALID_PARAMS, e.to_string())),
            }
        }

        methods::CONTROL_SET_BATTERY_LIMIT => {
            match serde_json::from_value::<ControlSetBatteryLimitParams>(req.params) {
                Ok(p) => match state.registry.set_battery_limit(p.enabled, p.limit_pct) {
                    Ok(power) => {
                        state.log_ring.push(
                            "INFO",
                            "control",
                            format!("Set battery limit enabled={} pct={}%", p.enabled, p.limit_pct),
                        );
                        ok_json(id, &power)
                    }
                    Err(e) => hal_err_to_rpc(id, e),
                },
                Err(e) => RpcResponse::err(id, RpcError::new(RpcError::INVALID_PARAMS, e.to_string())),
            }
        }

        methods::CONTROL_SET_GPU_MUX => {
            match serde_json::from_value::<ControlSetGpuMuxParams>(req.params) {
                Ok(p) => match state.registry.set_gpu_mux(p.mode) {
                    Ok(status) => {
                        state.log_ring.push("INFO", "control", format!("Set GPU MUX to {:?}", p.mode));
                        ok_json(id, &status)
                    }
                    Err(e) => hal_err_to_rpc(id, e),
                },
                Err(e) => RpcResponse::err(id, RpcError::new(RpcError::INVALID_PARAMS, e.to_string())),
            }
        }

        methods::CONTROL_SET_RGB => {
            let cfg = serde_json::from_value::<ControlSetRgbParams>(req.params.clone())
                .map(|p| p.config)
                .or_else(|_| serde_json::from_value::<LightingConfig>(req.params));
            match cfg {
                Ok(c) => match state.registry.set_rgb(&c) {
                    Ok(()) => {
                        state.log_ring.push("INFO", "control", format!("Updated RGB: {:?}", c.effect));
                        ok_json(id, &c)
                    }
                    Err(e) => hal_err_to_rpc(id, e),
                },
                Err(e) => RpcResponse::err(id, RpcError::new(RpcError::INVALID_PARAMS, e.to_string())),
            }
        }

        methods::PROFILE_REGISTER_GAME => {
            let rule = serde_json::from_value::<ProfileRegisterGameParams>(req.params.clone())
                .map(|p| p.rule)
                .or_else(|_| serde_json::from_value::<GameProfileRule>(req.params));
            match rule {
                Ok(r) => {
                    let mut rules = state.game_rules.lock().unwrap();
                    if let Some(existing) = rules.iter_mut().find(|x| x.id == r.id) {
                        *existing = r.clone();
                    } else {
                        rules.push(r.clone());
                    }
                    state.log_ring.push(
                        "INFO",
                        "profile",
                        format!("Registered game profile '{}' -> {:?}", r.executable, r.profile),
                    );
                    ok_json(id, &*rules)
                }
                Err(e) => RpcResponse::err(id, RpcError::new(RpcError::INVALID_PARAMS, e.to_string())),
            }
        }

        methods::LOGS_RECENT => {
            let params: LogsRecentParams =
                serde_json::from_value(req.params).unwrap_or_default();
            let entries = state.log_ring.recent(params.limit.unwrap_or(100));
            ok_json(id, &entries)
        }

        other => RpcResponse::err(
            id,
            RpcError::new(RpcError::METHOD_NOT_FOUND, format!("unknown method: {other}")),
        ),
    }
}

pub fn parse_rpc_line(line: &str) -> Result<RpcRequest, RpcResponse> {
    serde_json::from_str::<RpcRequest>(line).map_err(|e| {
        RpcResponse::err(0, RpcError::new(RpcError::PARSE_ERROR, format!("invalid JSON-RPC: {e}")))
    })
}

pub fn notification_line(method: &str, params: Value) -> String {
    let note = lomen_protocol::RpcNotification::new(method, params);
    let mut s = serde_json::to_string(&note).unwrap_or_default();
    s.push('\n');
    s
}
