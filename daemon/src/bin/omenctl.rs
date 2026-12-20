use std::path::PathBuf;

use clap::{Parser, Subcommand};
use omend_ipc::{
    methods, FanConfig, FanMode, PerformanceProfile, RpcNotification, RpcRequest, RpcResponse,
    DEFAULT_SOCKET_PATH, SOCKET_ENV_VAR,
};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

#[derive(Debug, Parser)]
#[command(name = "omenctl", version, about = "Thin CLI client for the omend hardware daemon")]
struct Cli {
    /// Path to omend Unix socket (defaults to $OMEND_SOCKET or /run/omend/omend.sock).
    #[arg(long)]
    socket: Option<PathBuf>,

    #[command(subcommand)]
    cmd: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Check daemon health and uptime.
    Ping,
    /// Print full hardware probe & capability manifest ("Nerd Mode").
    Doctor,
    /// Fetch a single telemetry snapshot.
    Telemetry,
    /// Stream live telemetry frames from omend.
    Watch {
        #[arg(long, default_value_t = 500)]
        interval_ms: u64,
    },
    /// Get or set performance profile (eco | balanced | performance).
    Profile {
        mode: Option<String>,
    },
    /// Quickly set fan mode (auto | max).
    Fan {
        mode: String,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let socket_path = cli
        .socket
        .or_else(|| std::env::var_os(SOCKET_ENV_VAR).map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(DEFAULT_SOCKET_PATH));

    let stream = UnixStream::connect(&socket_path).await.map_err(|e| {
        format!(
            "Failed to connect to omend at {}: {e}\nTip: start daemon in mock mode with `cargo run -p omend -- --mock`",
            socket_path.display()
        )
    })?;

    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);

    match cli.cmd {
        Command::Ping => {
            let res = rpc_call(&mut reader, &mut write_half, 1, methods::SYSTEM_PING, json!({})).await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Command::Doctor => {
            let res = rpc_call(&mut reader, &mut write_half, 1, methods::SYSTEM_DOCTOR, json!({})).await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Command::Telemetry => {
            let res = rpc_call(&mut reader, &mut write_half, 1, methods::TELEMETRY_SNAPSHOT, json!({})).await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Command::Watch { interval_ms } => {
            let _ = rpc_call(
                &mut reader,
                &mut write_half,
                1,
                methods::TELEMETRY_SUBSCRIBE,
                json!({ "interval_ms": interval_ms }),
            )
            .await?;
            let mut line = String::new();
            loop {
                line.clear();
                let n = reader.read_line(&mut line).await?;
                if n == 0 {
                    break;
                }
                if let Ok(notif) = serde_json::from_str::<RpcNotification>(line.trim()) {
                    if notif.method == methods::NOTIFY_TELEMETRY {
                        println!("{}", serde_json::to_string(&notif.params)?);
                    }
                }
            }
        }
        Command::Profile { mode } => {
            let res = match mode {
                None => rpc_call(&mut reader, &mut write_half, 1, methods::PROFILE_GET, json!({})).await?,
                Some(m) => {
                    let profile = match m.to_lowercase().as_str() {
                        "eco" | "low-power" | "quiet" => PerformanceProfile::Eco,
                        "balanced" => PerformanceProfile::Balanced,
                        "performance" | "perf" => PerformanceProfile::Performance,
                        _ => return Err(format!("Unknown profile '{m}'; use eco|balanced|performance").into()),
                    };
                    rpc_call(&mut reader, &mut write_half, 1, methods::PROFILE_SET, json!({ "profile": profile })).await?
                }
            };
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Command::Fan { mode } => {
            let current = rpc_call(&mut reader, &mut write_half, 1, methods::FAN_GET_CONFIG, json!({})).await?;
            let mut cfg: FanConfig = serde_json::from_value(current)?;
            cfg.mode = match mode.to_lowercase().as_str() {
                "auto" => FanMode::Auto,
                "max" => FanMode::Max,
                "curve" => FanMode::Curve,
                _ => return Err(format!("Unknown fan mode '{mode}'; use auto|max|curve").into()),
            };
            let res = rpc_call(&mut reader, &mut write_half, 2, methods::FAN_SET_CONFIG, json!({ "config": cfg })).await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
    }

    Ok(())
}

async fn rpc_call(
    reader: &mut BufReader<tokio::net::unix::OwnedReadHalf>,
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    id: u64,
    method: &str,
    params: Value,
) -> Result<Value, Box<dyn std::error::Error>> {
    let req = RpcRequest::new(id, method, params);
    let mut payload = serde_json::to_string(&req)?;
    payload.push('\n');
    writer.write_all(payload.as_bytes()).await?;

    let mut line = String::new();
    reader.read_line(&mut line).await?;
    let resp: RpcResponse = serde_json::from_str(line.trim())?;
    if let Some(err) = resp.error {
        return Err(format!("RPC error {}: {}", err.code, err.message).into());
    }
    Ok(resp.result.unwrap_or(Value::Null))
}
