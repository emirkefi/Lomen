mod adapters;
mod core;
mod ipc;

use std::path::PathBuf;

use clap::Parser;
use lomen_protocol::LINUX_DEFAULT_SOCKET;
use tokio::sync::watch;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

use crate::ipc::{spawn_telemetry_loop, DaemonState};

#[derive(Debug, Parser)]
#[command(name = "lomend", version, about = "Lomen cross-platform hardware control daemon")]
struct Args {
    /// Run with physics-driven simulated hardware (safe on any machine without root).
    #[arg(long)]
    mock: bool,

    /// Path to the local IPC socket (Unix domain socket on Linux, Named Pipe on Windows).
    #[arg(long)]
    socket: Option<PathBuf>,

    /// Unix group allowed to connect to the IPC socket (mode 0660).
    #[arg(long)]
    group: Option<String>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();

    let socket_path = args.socket.unwrap_or_else(|| {
        if args.mock {
            PathBuf::from("/tmp/lomend-mock.sock")
        } else {
            PathBuf::from(LINUX_DEFAULT_SOCKET)
        }
    });

    info!(
        version = env!("CARGO_PKG_VERSION"),
        mock = args.mock,
        socket = %socket_path.display(),
        "Starting lomend"
    );

    let registry = crate::adapters::build_registry(args.mock);
    let state = DaemonState::new(registry);

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    spawn_telemetry_loop(state.clone(), shutdown_rx.clone());

    // Handle SIGINT / SIGTERM gracefully so the safety watchdog always reverts fans to BIOS/Auto.
    let sig_tx = shutdown_tx.clone();
    tokio::spawn(async move {
        #[cfg(unix)]
        {
            let mut sigterm =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {
                    info!("Received SIGINT, shutting down lomend...");
                }
                _ = async {
                    if let Some(ref mut s) = sigterm {
                        s.recv().await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                } => {
                    info!("Received SIGTERM, shutting down lomend...");
                }
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
            info!("Received Ctrl+C, shutting down lomend...");
        }
        let _ = sig_tx.send(true);
    });

    #[cfg(unix)]
    if let Err(err) =
        crate::ipc::unix::run_unix_server(&socket_path, args.group.as_deref(), state.clone(), shutdown_rx).await
    {
        warn!(error = %err, "Unix IPC server exited with error");
    }

    #[cfg(windows)]
    if let Err(err) = crate::ipc::windows_pipe::run_windows_pipe_server(
        lomen_protocol::WINDOWS_DEFAULT_PIPE,
        state.clone(),
        shutdown_rx,
    )
    .await
    {
        warn!(error = %err, "Windows Named Pipe IPC server exited with error");
    }

    state.shutdown_safety_revert();
    info!("lomend stopped cleanly");
    Ok(())
}
