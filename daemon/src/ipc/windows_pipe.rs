//! Compile-safe Windows Named Pipe (`\\.\pipe\lomend`) IPC server stub.

use std::sync::Arc;

use tokio::sync::watch;

use crate::ipc::DaemonState;

#[cfg(windows)]
pub async fn run_windows_pipe_server(
    pipe_name: &str,
    _state: Arc<DaemonState>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> std::io::Result<()> {
    tracing::info!(pipe = pipe_name, "Windows Named Pipe IPC server stub active");
    while !*shutdown_rx.borrow() {
        if shutdown_rx.changed().await.is_err() {
            break;
        }
    }
    Ok(())
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub async fn run_windows_pipe_server(
    _pipe_name: &str,
    _state: Arc<DaemonState>,
    _shutdown_rx: watch::Receiver<bool>,
) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "Windows Named Pipe IPC is only available on Windows",
    ))
}
