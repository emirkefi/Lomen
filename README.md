# OmenDeck (`Lomen`)

**OmenDeck** is an open-source, privilege-separated HP OMEN Gaming Hub replacement for Linux.

It pairs a hardened Rust system daemon (`omend`) with a 60 FPS hardware-accelerated desktop GUI (**Tauri v2 + React + TypeScript**) communicating over a local Unix domain socket using typed JSON-RPC 2.0.

## Architecture

```text
┌─────────────────────────────────────┐         Unix Domain Socket          ┌──────────────────────────────────────────┐
│  OmenDeck Desktop GUI (unprivileged)│◄─────── /run/omend/omend.sock ─────►│     omend Daemon (root systemd unit)     │
│  Tauri v2 + React 19 + TypeScript   │       (chmod 0660, group: omend)    │  HAL + Safety Watchdog + Profile Store   │
│  - 60 FPS spring-interpolated HUD   │         NDJSON JSON-RPC 2.0         │  - hp-wmi platform_profile & fan PWM     │
│  - Interactive SVG fan curve editor │                                     │  - hwmon telemetry + 92°C safety guard   │
│  - TDP / GPU MUX / RGB / Diagnostics│                                     │  - Intel RAPL / RyzenAdj / GPU / RGB     │
└─────────────────────────────────────┘                                     └──────────────────────────────────────────┘
```

## Monorepo Layout

```text
Lomen/
├── Cargo.toml                 # Rust workspace (omend-ipc + daemon)
├── LICENSE                    # GPL-3.0-or-later
├── shared/
│   ├── omend-ipc/             # Rust typed JSON-RPC 2.0 schema & wire framing
│   └── ts/                    # Matching TypeScript IPC protocol types
├── daemon/                    # Privileged `omend` daemon + `omenctl` CLI
│   └── src/
│       ├── main.rs            # Daemon entrypoint, CLI flags (--mock, --socket)
│       ├── bin/omenctl.rs     # Thin CLI client for scripting & debugging
│       ├── server.rs          # Async Unix socket JSON-RPC server + event push
│       ├── watchdog.rs        # Mandatory thermal/RPM safety watchdog
│       ├── config.rs          # Persistent user profile & fan curve store
│       └── hal/               # Modular Hardware Abstraction Layer
│           ├── mod.rs         # HardwareBackend trait & capability probing
│           ├── mock.rs        # Full physics-driven mock simulator (--mock)
│           ├── linux.rs       # Real sysfs / hp-wmi / hwmon / RAPL / GPU / evdev
│           ├── platform.rs    # ACPI platform_profile & PPD coexistence
│           ├── hwmon.rs       # /sys/class/hwmon discovery & PWM control
│           ├── power.rs       # Intel RAPL & optional RyzenAdj TDP control
│           ├── gpu.rs         # nvidia-smi / DRM sysfs + supergfxctl/envycontrol
│           └── rgb.rs         # Keyboard zone RGB & OMEN key evdev listener
├── gui/                       # Unprivileged Tauri v2 + React/TS Desktop App
│   ├── src/                   # React UI, 60 FPS motion hooks, SVG curve editor
│   └── src-tauri/             # Tauri Rust bridge (Unix socket IPC + system tray)
├── systemd/                   # Hardened systemd unit, sysusers & tmpfiles configs
└── packaging/                 # Arch PKGBUILD & AppImage packaging notes
```

## Quick Start (Mock Mode — Safe on Any Linux Machine)

1. **Start `omend` in Mock Hardware Mode** (no root required):
   ```bash
   cargo run -p omend -- --mock --socket /tmp/omend-mock.sock
   ```

2. **Query it with `omenctl`** (in another terminal):
   ```bash
   cargo run -p omend --bin omenctl -- --socket /tmp/omend-mock.sock doctor
   cargo run -p omend --bin omenctl -- --socket /tmp/omend-mock.sock telemetry
   ```

3. **Launch the OmenDeck Desktop GUI**:
   ```bash
   cd gui
   npm install
   OMEND_SOCKET=/tmp/omend-mock.sock npm run tauri dev
   ```

## Running in Live Hardware Mode

1. Build and install `omend`, `omenctl`, and systemd units (see `packaging/PKGBUILD` or `packaging/APPIMAGE.md`).
2. Create the `omend` group and add your user:
   ```bash
   sudo groupadd -f omend
   sudo usermod -aG omend "$USER"
   ```
3. Start the daemon as root:
   ```bash
   sudo systemctl enable --now omend.service
   ```
4. Launch `omendeck` as your normal unprivileged user.

## License

Licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE).
