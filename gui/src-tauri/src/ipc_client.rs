use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use omend_ipc::{
    methods, RpcNotification, RpcRequest, RpcResponse, DEFAULT_SOCKET_PATH, SOCKET_ENV_VAR,
};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

static NEXT_REQ_ID: AtomicU64 = AtomicU64::new(1);
static IS_CONNECTED: AtomicBool = AtomicBool::new(false);

pub fn is_connected() -> bool {
    IS_CONNECTED.load(Ordering::Relaxed)
}

pub fn resolve_socket_path() -> PathBuf {
    if let Ok(env_path) = std::env::var(SOCKET_ENV_VAR) {
        if !env_path.trim().is_empty() {
            return PathBuf::from(env_path);
        }
    }
    let mock_path = PathBuf::from("/tmp/omend-mock.sock");
    if mock_path.exists() {
        return mock_path;
    }
    PathBuf::from(DEFAULT_SOCKET_PATH)
}

/// Spawn a local `omend --mock` process for safe unprivileged testing when no daemon is running.
pub fn spawn_local_mock_daemon() -> Result<String, String> {
    let mock_socket = "/tmp/omend-mock.sock";
    if PathBuf::from(mock_socket).exists() {
        return Ok(mock_socket.to_string());
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("omend"));
            // Typical workspace layout: gui/src-tauri/target/debug/omendeck -> ../../../target/debug/omend
            candidates.push(dir.join("../../../../target/debug/omend"));
            candidates.push(dir.join("../../../../target/release/omend"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("target/debug/omend"));
        candidates.push(cwd.join("../target/debug/omend"));
        candidates.push(cwd.join("target/release/omend"));
        candidates.push(cwd.join("../target/release/omend"));
    }
    candidates.push(PathBuf::from("omend"));

    let bin = candidates
        .into_iter()
        .find(|p| p.as_os_str() == "omend" || p.exists())
        .ok_or_else(|| "Could not locate `omend` binary. Run `cargo build -p omend` first.".to_string())?;

    Command::new(&bin)
        .args(["--mock", "--socket", mock_socket])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to spawn {}: {e}", bin.display()))?;

    Ok(mock_socket.to_string())
}

pub async fn send_rpc(method: &str, params: Value) -> Result<Value, String> {
    let socket = resolve_socket_path();
    let stream = UnixStream::connect(&socket).await.map_err(|e| {
        format!(
            "Cannot connect to omend at {}: {e}",
            socket.display()
        )
    })?;

    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);

    let id = NEXT_REQ_ID.fetch_add(1, Ordering::Relaxed);
    let req = RpcRequest::new(id, method, params);
    let mut payload = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    payload.push('\n');

    write_half
        .write_all(payload.as_bytes())
        .await
        .map_err(|e| e.to_string())?;

    let mut line = String::new();
    let n = reader
        .read_line(&mut line)
        .await
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("omend closed IPC connection unexpectedly".to_string());
    }

    let resp: RpcResponse = serde_json::from_str(line.trim()).map_err(|e| e.to_string())?;
    if let Some(err) = resp.error {
        return Err(format!("[{}] {}", err.code, err.message));
    }
    Ok(resp.result.unwrap_or(Value::Null))
}

/// Auto-reconnecting telemetry & event stream subscriber that forwards daemon notifications to the GUI.
pub fn spawn_event_stream(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let socket = resolve_socket_path();
            match UnixStream::connect(&socket).await {
                Ok(stream) => {
                    IS_CONNECTED.store(true, Ordering::Relaxed);
                    let _ = app.emit(
                        "omend://connection",
                        json!({ "connected": true, "socket": socket.display().to_string() }),
                    );

                    let (read_half, mut write_half) = stream.into_split();
                    let mut reader = BufReader::new(read_half);

                    let sub = RpcRequest::new(
                        NEXT_REQ_ID.fetch_add(1, Ordering::Relaxed),
                        methods::TELEMETRY_SUBSCRIBE,
                        json!({ "interval_ms": 500 }),
                    );
                    if let Ok(mut raw) = serde_json::to_string(&sub) {
                        raw.push('\n');
                        let _ = write_half.write_all(raw.as_bytes()).await;
                    }

                    let mut line = String::new();
                    loop {
                        line.clear();
                        match reader.read_line(&mut line).await {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {
                                if let Ok(notif) =
                                    serde_json::from_str::<RpcNotification>(line.trim())
                                {
                                    match notif.method.as_str() {
                                        methods::NOTIFY_TELEMETRY => {
                                            let _ = app.emit("omend://telemetry", notif.params);
                                        }
                                        methods::NOTIFY_WATCHDOG => {
                                            let _ = app.emit("omend://watchdog", notif.params);
                                        }
                                        methods::NOTIFY_OMEN_KEY => {
                                            let _ = app.emit("omend://omen-key", notif.params);
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }

                    IS_CONNECTED.store(false, Ordering::Relaxed);
                    let _ = app.emit(
                        "omend://connection",
                        json!({ "connected": false, "socket": socket.display().to_string() }),
                    );
                }
                Err(_) => {
                    IS_CONNECTED.store(false, Ordering::Relaxed);
                    let _ = app.emit(
                        "omend://connection",
                        json!({ "connected": false, "socket": socket.display().to_string() }),
                    );
                }
            }

            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
}
