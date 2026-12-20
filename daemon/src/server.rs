use std::ffi::CString;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;
use omend_ipc::{
    methods, FanMode, PingResponse, RpcError, RpcNotification, RpcRequest, RpcResponse,
    SetBatteryLimitParams, SetFanConfigParams, SetGpuMuxParams, SetLightingParams,
    SetOmenKeyActionParams, SetProfileParams, SetTdpParams, SubscribeParams, TelemetryFrame,
    WatchdogState, IPC_PROTOCOL_VERSION, RecentLogsParams,
};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{broadcast, watch};
use tracing::{error, info, warn};

use crate::config::{ConfigStore, DaemonConfig};
use crate::hal::{HalError, HardwareBackend};
use crate::log_ring::LogRing;
use crate::watchdog::SafetyWatchdog;

#[derive(Default)]
struct CurveHysteresis {
    last_cpu_temp: f32,
    last_gpu_temp: f32,
    last_cpu_duty: u8,
    last_gpu_duty: u8,
    initialized: bool,
}

pub struct DaemonState {
    pub started_at: Instant,
    pub backend: Box<dyn HardwareBackend>,
    pub config_store: ConfigStore,
    pub config: Mutex<DaemonConfig>,
    pub watchdog: Mutex<SafetyWatchdog>,
    hysteresis: Mutex<CurveHysteresis>,
    pub latest_telemetry: Mutex<Option<TelemetryFrame>>,
    pub logs: LogRing,
    pub events_tx: broadcast::Sender<RpcNotification>,
}

impl DaemonState {
    pub fn new(backend: Box<dyn HardwareBackend>, config_store: ConfigStore) -> Arc<Self> {
        let cfg = config_store.load();
        let (events_tx, _) = broadcast::channel(128);
        let state = Arc::new(Self {
            started_at: Instant::now(),
            backend,
            config_store,
            config: Mutex::new(cfg.clone()),
            watchdog: Mutex::new(SafetyWatchdog::default()),
            hysteresis: Mutex::new(CurveHysteresis::default()),
            latest_telemetry: Mutex::new(None),
            logs: LogRing::new(250),
            events_tx,
        });

        state.logs.push(
            "INFO",
            "omend",
            format!(
                "Daemon initialized (mock={}, config={})",
                state.backend.is_mock(),
                state.config_store.path().display()
            ),
        );

        // Apply persisted profile/lighting best-effort on startup
        if state.backend.capabilities().platform_profile {
            let _ = state.backend.set_profile(cfg.profile);
        }
        if state.backend.capabilities().keyboard_rgb {
            let _ = state.backend.set_lighting(cfg.lighting.clone());
        }

        state
    }

    pub fn shutdown_safety_revert(&self) {
        self.logs
            .push("WARN", "watchdog", "Daemon shutting down — reverting fans to BIOS/Auto");
        if let Err(err) = self.backend.revert_fans_to_auto() {
            warn!(error = %err, "Failed to revert fans to auto during shutdown");
        }
    }
}

/// Spawn the background 500ms telemetry poller, fan curve controller, and safety watchdog.
pub fn spawn_telemetry_loop(state: Arc<DaemonState>, mut shutdown_rx: watch::Receiver<bool>) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(500));
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                _ = ticker.tick() => {
                    tick_once(&state);
                }
            }
        }
    });
}

fn tick_once(state: &Arc<DaemonState>) {
    let Ok(mut frame) = state.backend.sample_telemetry() else {
        return;
    };

    // 1. Evaluate Safety Watchdog
    let (wd_state, wd_changed) = {
        let mut wd = state.watchdog.lock().unwrap();
        wd.evaluate(&frame)
    };
    frame.watchdog = wd_state.clone();

    if wd_changed {
        match &wd_state {
            WatchdogState::SafetyOverride { reason } => {
                warn!(%reason, "Safety watchdog triggered");
                state.logs.push("ERROR", "watchdog", reason.clone());
                let _ = state.backend.apply_fan_control(FanMode::Max, 100, 100);
            }
            WatchdogState::Healthy => {
                info!("Safety watchdog recovered to Healthy");
                state
                    .logs
                    .push("INFO", "watchdog", "Temperatures safe — watchdog returned to Healthy");
            }
        }
        let _ = state.events_tx.send(RpcNotification::new(
            methods::NOTIFY_WATCHDOG,
            json!({ "state": wd_state, "timestamp": Utc::now() }),
        ));
    }

    // 2. Apply Fan Curve with hysteresis when Healthy and in Curve mode
    if matches!(wd_state, WatchdogState::Healthy) {
        let fan_cfg = state.config.lock().unwrap().fan.clone();
        if fan_cfg.mode == FanMode::Curve && state.backend.capabilities().fan_curve_control {
            let (cpu_duty, gpu_duty) = {
                let mut h = state.hysteresis.lock().unwrap();
                let target_cpu = fan_cfg.cpu_curve.evaluate(frame.cpu_temp_c);
                let target_gpu = fan_cfg.gpu_curve.evaluate(frame.gpu_temp_c);

                if !h.initialized {
                    h.initialized = true;
                    h.last_cpu_temp = frame.cpu_temp_c;
                    h.last_gpu_temp = frame.gpu_temp_c;
                    h.last_cpu_duty = target_cpu;
                    h.last_gpu_duty = target_gpu;
                } else {
                    let hyst_cpu = fan_cfg.cpu_curve.hysteresis_c as f32;
                    if target_cpu > h.last_cpu_duty
                        || (h.last_cpu_temp - frame.cpu_temp_c) >= hyst_cpu
                    {
                        h.last_cpu_duty = target_cpu;
                        h.last_cpu_temp = frame.cpu_temp_c;
                    }
                    let hyst_gpu = fan_cfg.gpu_curve.hysteresis_c as f32;
                    if target_gpu > h.last_gpu_duty
                        || (h.last_gpu_temp - frame.gpu_temp_c) >= hyst_gpu
                    {
                        h.last_gpu_duty = target_gpu;
                        h.last_gpu_temp = frame.gpu_temp_c;
                    }
                }
                (h.last_cpu_duty, h.last_gpu_duty)
            };
            let _ = state
                .backend
                .apply_fan_control(FanMode::Curve, cpu_duty, gpu_duty);
        }
    }

    *state.latest_telemetry.lock().unwrap() = Some(frame.clone());

    let _ = state.events_tx.send(RpcNotification::new(
        methods::NOTIFY_TELEMETRY,
        serde_json::to_value(&frame).unwrap_or(Value::Null),
    ));
}

/// Bind the Unix domain socket, apply strict permissions (`0660` + optional group), and serve JSON-RPC clients.
pub async fn run_unix_server(
    socket_path: &Path,
    group_name: Option<&str>,
    state: Arc<DaemonState>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> std::io::Result<()> {
    if let Some(parent) = socket_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    if socket_path.exists() {
        let _ = std::fs::remove_file(socket_path);
    }

    let listener = UnixListener::bind(socket_path)?;
    configure_socket_permissions(socket_path, group_name);

    info!(socket = %socket_path.display(), "omend IPC server listening");
    state.logs.push(
        "INFO",
        "ipc",
        format!("Listening on Unix socket {}", socket_path.display()),
    );

    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            res = listener.accept() => {
                match res {
                    Ok((stream, _addr)) => {
                        let st = Arc::clone(&state);
                        let sub_shutdown = shutdown_rx.clone();
                        tokio::spawn(async move {
                            handle_client(stream, st, sub_shutdown).await;
                        });
                    }
                    Err(err) => {
                        error!(error = %err, "Failed to accept Unix socket client");
                    }
                }
            }
        }
    }

    let _ = std::fs::remove_file(socket_path);
    Ok(())
}

fn configure_socket_permissions(socket_path: &Path, group_name: Option<&str>) {
    // Allow owner + group read/write (0660) so unprivileged members of `omend` group can connect.
    if let Err(err) = std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o660))
    {
        warn!(error = %err, "Failed to chmod 0660 on IPC socket");
    }

    if let Some(grp) = group_name {
        if let Ok(c_grp) = CString::new(grp) {
            unsafe {
                let gr = libc::getgrnam(c_grp.as_ptr());
                if !gr.is_null() {
                    let gid = (*gr).gr_gid;
                    if let Ok(c_path) = CString::new(socket_path.to_string_lossy().as_bytes()) {
                        let rc = libc::chown(c_path.as_ptr(), libc::uid_t::MAX, gid);
                        if rc != 0 {
                            warn!(group = grp, "Could not chown socket group (non-root?)");
                        }
                    }
                } else {
                    warn!(group = grp, "Unix group not found; keeping default socket group");
                }
            }
        }
    }
}

async fn handle_client(
    stream: UnixStream,
    state: Arc<DaemonState>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    let mut events_rx = state.events_tx.subscribe();
    let mut subscribed = false;
    let mut min_interval = Duration::from_millis(500);
    let mut last_push = Instant::now() - Duration::from_secs(10);

    loop {
        line.clear();
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            ev = events_rx.recv(), if subscribed => {
                if let Ok(notif) = ev {
                    if notif.method == methods::NOTIFY_TELEMETRY && last_push.elapsed() < min_interval {
                        continue;
                    }
                    if notif.method == methods::NOTIFY_TELEMETRY {
                        last_push = Instant::now();
                    }
                    if let Ok(mut payload) = serde_json::to_string(&notif) {
                        payload.push('\n');
                        if write_half.write_all(payload.as_bytes()).await.is_err() {
                            break;
                        }
                    }
                }
            }
            read_res = reader.read_line(&mut line) => {
                match read_res {
                    Ok(0) => break, // EOF
                    Ok(_) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        let resp = match serde_json::from_str::<RpcRequest>(trimmed) {
                            Ok(req) => {
                                if req.method == methods::TELEMETRY_SUBSCRIBE {
                                    let p: SubscribeParams = serde_json::from_value(req.params.clone())
                                        .unwrap_or(SubscribeParams { interval_ms: 500 });
                                    let clamped = p.interval_ms.clamp(250, 5000);
                                    subscribed = true;
                                    min_interval = Duration::from_millis(clamped);
                                    RpcResponse::ok(req.id, json!({ "subscribed": true, "interval_ms": clamped }))
                                } else if req.method == methods::TELEMETRY_UNSUBSCRIBE {
                                    subscribed = false;
                                    RpcResponse::ok(req.id, json!({ "subscribed": false }))
                                } else {
                                    dispatch_rpc(&state, req)
                                }
                            }
                            Err(err) => RpcResponse::err(
                                0,
                                RpcError::new(RpcError::PARSE_ERROR, format!("Invalid JSON-RPC: {err}")),
                            ),
                        };

                        if let Ok(mut out) = serde_json::to_string(&resp) {
                            out.push('\n');
                            if write_half.write_all(out.as_bytes()).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
        }
    }
}

fn map_hal_err(err: HalError) -> RpcError {
    match err {
        HalError::Unsupported(m) => RpcError::new(RpcError::UNSUPPORTED_FEATURE, m),
        HalError::InvalidParam(m) => RpcError::new(RpcError::INVALID_PARAMS, m),
        HalError::Io(m) => RpcError::new(RpcError::HARDWARE_ERROR, m),
    }
}

fn dispatch_rpc(state: &Arc<DaemonState>, req: RpcRequest) -> RpcResponse {
    let id = req.id;
    match dispatch_rpc_inner(state, req) {
        Ok(val) => RpcResponse::ok(id, val),
        Err(err) => RpcResponse::err(id, err),
    }
}

fn dispatch_rpc_inner(state: &Arc<DaemonState>, req: RpcRequest) -> Result<Value, RpcError> {
    match req.method.as_str() {
        methods::SYSTEM_PING => Ok(serde_json::to_value(PingResponse {
            ok: true,
            daemon_version: env!("CARGO_PKG_VERSION").to_string(),
            protocol_version: IPC_PROTOCOL_VERSION.to_string(),
            uptime_secs: state.started_at.elapsed().as_secs(),
            mock_mode: state.backend.is_mock(),
        })
        .unwrap()),

        methods::SYSTEM_DOCTOR => Ok(serde_json::to_value(state.backend.doctor_report()).unwrap()),

        methods::SYSTEM_CAPABILITIES => {
            Ok(serde_json::to_value(state.backend.capabilities()).unwrap())
        }

        methods::TELEMETRY_SNAPSHOT => {
            let cached = state.latest_telemetry.lock().unwrap().clone();
            let frame = match cached {
                Some(f) => Ok(f),
                None => state.backend.sample_telemetry().map_err(map_hal_err),
            }?;
            Ok(serde_json::to_value(frame).unwrap())
        }

        methods::PROFILE_GET => {
            let p = state.backend.get_profile().map_err(map_hal_err)?;
            Ok(json!({ "profile": p }))
        }

        methods::PROFILE_SET => {
            let params: SetProfileParams = serde_json::from_value(req.params)
                .map_err(|e| RpcError::new(RpcError::INVALID_PARAMS, e.to_string()))?;
            let applied = state.backend.set_profile(params.profile).map_err(map_hal_err)?;
            {
                let mut cfg = state.config.lock().unwrap();
                cfg.profile = applied;
                state.config_store.save(&cfg);
            }
            state
                .logs
                .push("INFO", "profile", format!("Switched performance profile to {applied:?}"));
            Ok(json!({ "profile": applied }))
        }

        methods::FAN_GET_CONFIG => {
            let fan = state.config.lock().unwrap().fan.clone();
            Ok(serde_json::to_value(fan).unwrap())
        }

        methods::FAN_SET_CONFIG => {
            let wd = state.watchdog.lock().unwrap().state();
            if matches!(wd, WatchdogState::SafetyOverride { .. }) {
                return Err(RpcError::new(
                    RpcError::WATCHDOG_LOCKED,
                    "Fan control is locked by thermal safety watchdog until temperatures recover",
                ));
            }
            let params: SetFanConfigParams = serde_json::from_value(req.params)
                .map_err(|e| RpcError::new(RpcError::INVALID_PARAMS, e.to_string()))?;
            let fan = params.config;
            let (cpu_duty, gpu_duty) = match fan.mode {
                FanMode::Auto => (0, 0),
                FanMode::Max => (100, 100),
                FanMode::Manual => (fan.manual_cpu_pct, fan.manual_gpu_pct),
                FanMode::Curve => {
                    let latest = state.latest_telemetry.lock().unwrap().clone();
                    let ct = latest.as_ref().map(|f| f.cpu_temp_c).unwrap_or(55.0);
                    let gt = latest.as_ref().map(|f| f.gpu_temp_c).unwrap_or(50.0);
                    (fan.cpu_curve.evaluate(ct), fan.gpu_curve.evaluate(gt))
                }
            };
            state
                .backend
                .apply_fan_control(fan.mode, cpu_duty, gpu_duty)
                .map_err(map_hal_err)?;
            {
                let mut cfg = state.config.lock().unwrap();
                cfg.fan = fan.clone();
                state.config_store.save(&cfg);
            }
            state
                .logs
                .push("INFO", "fan", format!("Applied fan mode {:?} (CPU {}% / GPU {}%)", fan.mode, cpu_duty, gpu_duty));
            Ok(serde_json::to_value(fan).unwrap())
        }

        methods::POWER_GET_CONFIG => {
            let power = state.backend.get_power_config().map_err(map_hal_err)?;
            Ok(serde_json::to_value(power).unwrap())
        }

        methods::POWER_SET_TDP => {
            let params: SetTdpParams = serde_json::from_value(req.params)
                .map_err(|e| RpcError::new(RpcError::INVALID_PARAMS, e.to_string()))?;
            let power = state
                .backend
                .set_tdp(params.cpu_pl1_watts, params.cpu_pl2_watts)
                .map_err(map_hal_err)?;
            {
                let mut cfg = state.config.lock().unwrap();
                cfg.cpu_pl1_watts = Some(power.cpu_pl1_watts);
                cfg.cpu_pl2_watts = Some(power.cpu_pl2_watts);
                state.config_store.save(&cfg);
            }
            state.logs.push(
                "INFO",
                "power",
                format!("Updated CPU TDP: PL1={}W, PL2={}W", power.cpu_pl1_watts, power.cpu_pl2_watts),
            );
            Ok(serde_json::to_value(power).unwrap())
        }

        methods::POWER_SET_BATTERY_LIMIT => {
            let params: SetBatteryLimitParams = serde_json::from_value(req.params)
                .map_err(|e| RpcError::new(RpcError::INVALID_PARAMS, e.to_string()))?;
            let power = state
                .backend
                .set_battery_charge_limit(params.enabled, params.limit_pct)
                .map_err(map_hal_err)?;
            {
                let mut cfg = state.config.lock().unwrap();
                cfg.battery_charge_limit_enabled = power.battery_charge_limit_enabled;
                cfg.battery_charge_limit_pct = power.battery_charge_limit_pct;
                state.config_store.save(&cfg);
            }
            state.logs.push(
                "INFO",
                "power",
                format!(
                    "Battery charge limit: enabled={}, cap={}%",
                    power.battery_charge_limit_enabled, power.battery_charge_limit_pct
                ),
            );
            Ok(serde_json::to_value(power).unwrap())
        }

        methods::GPU_GET_STATUS => {
            let status = state.backend.get_gpu_status().map_err(map_hal_err)?;
            Ok(serde_json::to_value(status).unwrap())
        }

        methods::GPU_SET_MUX_MODE => {
            let params: SetGpuMuxParams = serde_json::from_value(req.params)
                .map_err(|e| RpcError::new(RpcError::INVALID_PARAMS, e.to_string()))?;
            let status = state
                .backend
                .set_gpu_mux_mode(params.mode)
                .map_err(map_hal_err)?;
            state
                .logs
                .push("INFO", "gpu", format!("Requested GPU MUX switch to {:?}", params.mode));
            Ok(serde_json::to_value(status).unwrap())
        }

        methods::LIGHTING_GET_CONFIG => {
            let lighting = state.backend.get_lighting().map_err(map_hal_err)?;
            Ok(serde_json::to_value(lighting).unwrap())
        }

        methods::LIGHTING_SET_CONFIG => {
            let params: SetLightingParams = serde_json::from_value(req.params)
                .map_err(|e| RpcError::new(RpcError::INVALID_PARAMS, e.to_string()))?;
            let applied = state
                .backend
                .set_lighting(params.config)
                .map_err(map_hal_err)?;
            {
                let mut cfg = state.config.lock().unwrap();
                cfg.lighting = applied.clone();
                state.config_store.save(&cfg);
            }
            state.logs.push(
                "INFO",
                "rgb",
                format!("Updated keyboard RGB: effect={:?}, brightness={}%", applied.effect, applied.brightness_pct),
            );
            Ok(serde_json::to_value(applied).unwrap())
        }

        methods::OMEN_KEY_GET_ACTION => {
            let action = state.config.lock().unwrap().omen_key_action;
            Ok(json!({ "action": action }))
        }

        methods::OMEN_KEY_SET_ACTION => {
            let params: SetOmenKeyActionParams = serde_json::from_value(req.params)
                .map_err(|e| RpcError::new(RpcError::INVALID_PARAMS, e.to_string()))?;
            {
                let mut cfg = state.config.lock().unwrap();
                cfg.omen_key_action = params.action;
                state.config_store.save(&cfg);
            }
            state
                .logs
                .push("INFO", "omen_key", format!("Set OMEN key action to {:?}", params.action));
            Ok(json!({ "action": params.action }))
        }

        methods::LOGS_RECENT => {
            let params: RecentLogsParams = serde_json::from_value(req.params)
                .unwrap_or(RecentLogsParams { limit: 100 });
            let entries = state.logs.recent(params.limit.clamp(1, 250));
            Ok(serde_json::to_value(entries).unwrap())
        }

        other => Err(RpcError::new(
            RpcError::METHOD_NOT_FOUND,
            format!("Unknown RPC method: {other}"),
        )),
    }
}
