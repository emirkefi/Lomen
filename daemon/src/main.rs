mod config;
mod hal;
mod log_ring;
mod server;
mod watchdog;

use std::path::PathBuf;

use clap::Parser;
use omend_ipc::DEFAULT_SOCKET_PATH;
use tokio::sync::watch;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

use crate::config::ConfigStore;
use crate::hal::create_backend;
use crate::server::{run_unix_server, spawn_telemetry_loop, DaemonState};

#[derive(Debug, Parser)]
#[command(name = "omend", version, about = "OmenDeck privileged hardware control daemon")]
struct Args {
    /// Run with physics-driven simulated hardware (safe on any machine without root).
    #[arg(long)]
    mock: bool,

    /// Path to the local Unix domain socket.
    #[arg(long)]
    socket: Option<PathBuf>,

    /// Unix group allowed to connect to the IPC socket (mode 0660).
    #[arg(long)]
    group: Option<String>,

    /// Path to persisted daemon configuration JSON.
    #[arg(long)]
    config: Option<PathBuf>,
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
            PathBuf::from("/tmp/omend-mock.sock")
        } else {
            PathBuf::from(DEFAULT_SOCKET_PATH)
        }
    });

    let config_path = args.config.unwrap_or_else(|| {
        if args.mock {
            PathBuf::from("/tmp/omend-mock-config.json")
        } else {
            PathBuf::from("/var/lib/omend/config.json")
        }
    });

    info!(
        version = env!("CARGO_PKG_VERSION"),
        mock = args.mock,
        socket = %socket_path.display(),
        "Starting omend"
    );

    let backend = create_backend(args.mock);
    let config_store = ConfigStore::new(config_path);
    let state = DaemonState::new(backend, config_store);

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    spawn_telemetry_loop(state.clone(), shutdown_rx.clone());

    // Handle SIGINT / SIGTERM gracefully so the safety watchdog always reverts fans to BIOS/Auto
    let sig_tx = shutdown_tx.clone();
    tokio::spawn(async move {
        let mut sigterm =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                info!("Received SIGINT, shutting down omend...");
            }
            _ = async {
                if let Some(ref mut s) = sigterm {
                    s.recv().await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {
                info!("Received SIGTERM, shutting down omend...");
            }
        }
        let _ = sig_tx.send(true);
    });

    if let Err(err) = run_unix_server(&socket_path, args.group.as_deref(), state.clone(), shutdown_rx).await {
        warn!(error = %err, "IPC server exited with error");
    }

    state.shutdown_safety_revert();
    info!("omend stopped cleanly");
    Ok(())
}
