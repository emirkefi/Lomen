use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use lomen_protocol::{
    methods, RpcNotification, RpcRequest, RpcResponse, LINUX_DEFAULT_SOCKET, SOCKET_ENV_VAR,
};
#[cfg(windows)]
use lomen_protocol::WINDOWS_DEFAULT_PIPE;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
#[cfg(unix)]
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
#[cfg(unix)]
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
    #[cfg(windows)]
    {
        return PathBuf::from(WINDOWS_DEFAULT_PIPE);
    }
    #[cfg(unix)]
    {
        let mock_path = PathBuf::from("/tmp/lomend-mock.sock");
        if std::os::unix::net::UnixStream::connect(&mock_path).is_ok() {
            return mock_path;
        }
        PathBuf::from(LINUX_DEFAULT_SOCKET)
    }
}

/// Spawn a local `lomend --mock` process for safe unprivileged testing when no daemon is running.
pub fn spawn_local_mock_daemon() -> Result<String, String> {
    let mock_socket = "/tmp/lomend-mock.sock";
    #[cfg(unix)]
    {
        if std::os::unix::net::UnixStream::connect(mock_socket).is_ok() {
            return Ok(mock_socket.to_string());
        }
        if PathBuf::from(mock_socket).exists() {
            let _ = std::fs::remove_file(mock_socket);
        }
    }
    #[cfg(not(unix))]
    {
        if PathBuf::from(mock_socket).exists() {
            return Ok(mock_socket.to_string());
        }
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("lomend"));
            candidates.push(dir.join("../../../../target/debug/lomend"));
            candidates.push(dir.join("../../../../target/release/lomend"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("target/debug/lomend"));
        candidates.push(cwd.join("../target/debug/lomend"));
        candidates.push(cwd.join("target/release/lomend"));
        candidates.push(cwd.join("../target/release/lomend"));
    }
    candidates.push(PathBuf::from("lomend"));

    let bin = candidates
        .into_iter()
        .find(|p| p.as_os_str() == "lomend" || p.exists())
        .ok_or_else(|| "Could not locate `lomend` binary. Run `cargo build -p lomend` first.".to_string())?;

    Command::new(&bin)
        .args(["--mock", "--socket", mock_socket])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to spawn {}: {e}", bin.display()))?;

    Ok(mock_socket.to_string())
}

#[cfg(unix)]
pub async fn send_rpc(method: &str, params: Value) -> Result<Value, String> {
    let socket = resolve_socket_path();
    let stream = UnixStream::connect(&socket).await.map_err(|e| {
        format!(
            "Cannot connect to lomend at {}: {e}",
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
        return Err("lomend closed IPC connection unexpectedly".to_string());
    }

    let resp: RpcResponse = serde_json::from_str(line.trim()).map_err(|e| e.to_string())?;
    if let Some(err) = resp.error {
        return Err(format!("[{}] {}", err.code, err.message));
    }
    Ok(resp.result.unwrap_or(Value::Null))
}

#[cfg(windows)]
pub async fn send_rpc(_method: &str, _params: Value) -> Result<Value, String> {
    let pipe = resolve_socket_path();
    Err(format!(
        "Windows Named Pipe IPC client stub ({}) not yet implemented",
        pipe.display()
    ))
}

/// Auto-reconnecting telemetry & event stream subscriber that forwards daemon notifications to the GUI.
#[cfg(unix)]
pub fn spawn_event_stream(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let socket = resolve_socket_path();
            match UnixStream::connect(&socket).await {
                Ok(stream) => {
                    IS_CONNECTED.store(true, Ordering::Relaxed);
                    let _ = app.emit(
                        "lomend://connection",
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
                                            let _ = app.emit("lomend://telemetry", notif.params);
                                        }
                                        methods::NOTIFY_WATCHDOG => {
                                            let _ = app.emit("lomend://watchdog", notif.params);
                                        }
                                        methods::NOTIFY_HOTKEY => {
                                            let _ = app.emit("lomend://hotkey", notif.params);
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }

                    IS_CONNECTED.store(false, Ordering::Relaxed);
                    let _ = app.emit(
                        "lomend://connection",
                        json!({ "connected": false, "socket": socket.display().to_string() }),
                    );
                }
                Err(_) => {
                    IS_CONNECTED.store(false, Ordering::Relaxed);
                    let _ = app.emit(
                        "lomend://connection",
                        json!({ "connected": false, "socket": socket.display().to_string() }),
                    );
                }
            }

            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
}

#[cfg(windows)]
pub fn spawn_event_stream(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let pipe = resolve_socket_path();
        IS_CONNECTED.store(false, Ordering::Relaxed);
        let _ = app.emit(
            "lomend://connection",
            json!({ "connected": false, "socket": pipe.display().to_string() }),
        );
    });
}
