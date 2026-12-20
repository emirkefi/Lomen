# OmenDeck IPC Protocol (`omend-ipc` v1.0.0)

## Transport & Security
- **Socket:** Local Unix Domain Socket (`AF_UNIX`, `SOCK_STREAM`)
  - Production: `/run/omend/omend.sock` (`root:omend`, mode `0660`)
  - Mock/Dev: `/tmp/omend-mock.sock` (or `$OMEND_SOCKET`)
- **Framing:** Newline-Delimited JSON (NDJSON) — one JSON-RPC 2.0 message per `\n`.
- **Privilege Boundary:** The GUI and `omenctl` run strictly unprivileged. All sysfs, WMI, RAPL, `evdev`, and GPU MUX writes happen exclusively inside `omend`.

## Methods

| Method | Params | Result |
|---|---|---|
| `system.ping` | `{}` | `PingResponse` |
| `system.doctor` | `{}` | `DoctorReport` |
| `system.capabilities` | `{}` | `CapabilityManifest` |
| `telemetry.snapshot` | `{}` | `TelemetryFrame` |
| `telemetry.subscribe` | `{ interval_ms?: number }` | `{ subscribed: true, interval_ms }` |
| `telemetry.unsubscribe` | `{}` | `{ subscribed: false }` |
| `profile.get` | `{}` | `{ profile: PerformanceProfile }` |
| `profile.set` | `{ profile: PerformanceProfile }` | `{ profile: PerformanceProfile }` |
| `fan.get_config` | `{}` | `FanConfig` |
| `fan.set_config` | `{ config: FanConfig }` | `FanConfig` |
| `power.get_config` | `{}` | `PowerConfig` |
| `power.set_tdp` | `{ cpu_pl1_watts, cpu_pl2_watts }` | `PowerConfig` |
| `power.set_battery_limit` | `{ enabled, limit_pct }` | `PowerConfig` |
| `gpu.get_status` | `{}` | `GpuStatus` |
| `gpu.set_mux_mode` | `{ mode: GpuMuxMode }` | `GpuStatus` |
| `lighting.get_config` | `{}` | `LightingConfig` |
| `lighting.set_config` | `{ config: LightingConfig }` | `LightingConfig` |
| `omen_key.get_action` | `{}` | `{ action: OmenKeyAction }` |
| `omen_key.set_action` | `{ action: OmenKeyAction }` | `{ action: OmenKeyAction }` |
| `logs.recent` | `{ limit?: number }` | `DaemonLogEntry[]` |

## Server-Push Notifications

| Method | Payload |
|---|---|
| `telemetry.update` | `TelemetryFrame` (pushed every 500–1000ms to subscribers) |
| `omen.key_pressed` | `{ action: OmenKeyAction, timestamp: string }` |
| `watchdog.alert` | `{ state: WatchdogState, timestamp: string }` |
