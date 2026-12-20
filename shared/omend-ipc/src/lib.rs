//! Shared typed IPC protocol for OmenDeck (`omend` daemon <-> GUI / `omenctl` CLI).
//!
//! Wire format: newline-delimited JSON (NDJSON) carrying JSON-RPC 2.0 envelopes
//! over a local Unix domain socket (`/run/omend/omend.sock` by default).

pub mod rpc;
pub mod types;

pub use rpc::*;
pub use types::*;

/// Default production Unix domain socket path managed by systemd `RuntimeDirectory=omend`.
pub const DEFAULT_SOCKET_PATH: &str = "/run/omend/omend.sock";

/// Environment variable override used for development and `--mock` mode.
pub const SOCKET_ENV_VAR: &str = "OMEND_SOCKET";

/// Protocol semantic version for client/daemon compatibility checks.
pub const IPC_PROTOCOL_VERSION: &str = "1.0.0";
