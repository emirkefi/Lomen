//! Unix domain socket NDJSON JSON-RPC 2.0 server (`/run/lomend.sock` on Linux).

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;

use lomen_protocol::methods;
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::watch;
use tracing::{debug, info, warn};

use crate::ipc::{handle_rpc_request, notification_line, parse_rpc_line, DaemonState};

pub async fn run_unix_server(
    socket_path: &Path,
    group: Option<&str>,
    state: Arc<DaemonState>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> std::io::Result<()> {
    if let Some(parent) = socket_path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    if socket_path.exists() {
        let _ = std::fs::remove_file(socket_path);
    }

    let listener = UnixListener::bind(socket_path)?;
    configure_socket_permissions(socket_path, group);
    info!(socket = %socket_path.display(), "Listening on Unix domain socket");

    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            accepted = listener.accept() => {
                match accepted {
                    Ok((stream, _)) => {
                        let st = state.clone();
                        let rx = shutdown_rx.clone();
                        tokio::spawn(async move {
                            if let Err(err) = handle_client(stream, st, rx).await {
                                debug!(error = %err, "IPC client disconnected");
                            }
                        });
                    }
                    Err(err) => {
                        warn!(error = %err, "UnixListener accept error");
                    }
                }
            }
        }
    }

    let _ = std::fs::remove_file(socket_path);
    Ok(())
}

async fn handle_client(
    stream: UnixStream,
    state: Arc<DaemonState>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> std::io::Result<()> {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    let mut subscribed = false;

    let mut telemetry_rx = state.telemetry_tx.subscribe();
    let mut watchdog_rx = state.watchdog_tx.subscribe();

    loop {
        line.clear();
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            read_res = reader.read_line(&mut line) => {
                let n = read_res?;
                if n == 0 {
                    break;
                }
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let resp = match parse_rpc_line(trimmed) {
                    Ok(req) => handle_rpc_request(req, &state, &mut subscribed),
                    Err(err_resp) => err_resp,
                };
                let mut out = serde_json::to_string(&resp).unwrap_or_default();
                out.push('\n');
                write_half.write_all(out.as_bytes()).await?;
            }
            frame_res = telemetry_rx.recv(), if subscribed => {
                if let Ok(frame) = frame_res {
                    if let Ok(val) = serde_json::to_value(&frame) {
                        let payload = notification_line(methods::NOTIFY_TELEMETRY, val);
                        write_half.write_all(payload.as_bytes()).await?;
                    }
                }
            }
            alert_res = watchdog_rx.recv(), if subscribed => {
                if let Ok(reason) = alert_res {
                    let payload = notification_line(methods::NOTIFY_WATCHDOG, json!({ "reason": reason }));
                    write_half.write_all(payload.as_bytes()).await?;
                }
            }
        }
    }
    Ok(())
}

fn configure_socket_permissions(socket_path: &Path, group: Option<&str>) {
    if let Some(group_name) = group {
        if let Ok(c_name) = std::ffi::CString::new(group_name) {
            unsafe {
                let grp = libc::getgrnam(c_name.as_ptr());
                if !grp.is_null() {
                    let gid = (*grp).gr_gid;
                    if let Ok(c_path) = std::ffi::CString::new(socket_path.to_string_lossy().as_bytes()) {
                        let _ = libc::chown(c_path.as_ptr(), u32::MAX, gid);
                    }
                }
            }
        }
        let _ = std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o660));
    } else {
        let _ = std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o666));
    }
}
