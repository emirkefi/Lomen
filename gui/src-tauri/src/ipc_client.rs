use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use omend_ipc::{
    methods, RpcNotification, RpcRequest, RpcResponse, DEFAULT_SOCKET_PATH, SOCKET_ENV_VAR,
};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

static NEXT_REQ_ID: AtomicU64 = AtomicU64::new(1);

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

                    let _ = app.emit(
                        "omend://connection",
                        json!({ "connected": false, "socket": socket.display().to_string() }),
                    );
                }
                Err(_) => {
                    let _ = app.emit(
                        "omend://connection",
                        json!({ "connected": false, "socket": socket.display().to_string() }),
                    );
                }
            }

            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}
