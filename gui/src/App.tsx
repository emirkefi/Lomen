import React, { useCallback, useEffect, useMemo, useState } from "react";
import {
  Activity,
  AlertTriangle,
  Fan,
  Keyboard,
  LayoutDashboard,
  Play,
  RefreshCw,
  Sparkles,
  Terminal,
  Zap,
} from "lucide-react";
import type {
  CapabilityManifest,
  DaemonLogEntry,
  DoctorReport,
  FanConfig,
  GameProfileRule,
  GpuMuxMode,
  GpuStatus,
  LightingConfig,
  PerformanceProfile,
  PowerConfig,
  TelemetryFrame,
} from "../../shared/protocol/ts/protocol";
import {
  getConnectionStatus,
  getSocketPath,
  isTauriRuntime,
  rpcCall,
  startMockDaemon,
  subscribeDaemonStream,
} from "./lib/ipc";
import { OverviewView } from "./views/OverviewView";
import { FanStudioView } from "./views/FanStudioView";
import { PowerGpuView } from "./views/PowerGpuView";
import { LightingView } from "./views/LightingView";
import { DiagnosticsView } from "./views/DiagnosticsView";

type TabId = "overview" | "fans" | "power" | "lighting" | "diagnostics";

const DEFAULT_FAN: FanConfig = {
  mode: "auto",
  manual_cpu_pct: 55,
  manual_gpu_pct: 55,
  cpu_curve: {
    points: [
      { temp_c: 40, duty_pct: 25 },
      { temp_c: 55, duty_pct: 40 },
      { temp_c: 70, duty_pct: 65 },
      { temp_c: 82, duty_pct: 85 },
      { temp_c: 90, duty_pct: 100 },
    ],
    hysteresis_c: 3,
  },
  gpu_curve: {
    points: [
      { temp_c: 40, duty_pct: 20 },
      { temp_c: 55, duty_pct: 40 },
      { temp_c: 68, duty_pct: 65 },
      { temp_c: 78, duty_pct: 85 },
      { temp_c: 86, duty_pct: 100 },
    ],
    hysteresis_c: 3,
  },
};

const DEFAULT_POWER: PowerConfig = {
  cpu_pl1_watts: 55,
  cpu_pl2_watts: 90,
  min_watts: 15,
  max_watts: 115,
  battery_charge_limit_enabled: false,
  battery_charge_limit_pct: 80,
  backend: "probing",
};

const DEFAULT_GPU: GpuStatus = {
  name: "Probing GPU...",
  driver: "--",
  current_mode: "hybrid",
  pending_mode: null,
  reboot_required: false,
  mux_backend: "none",
  supported_modes: ["hybrid"],
};

const DEFAULT_LIGHTING: LightingConfig = {
  enabled: true,
  effect: "static",
  brightness_pct: 80,
  speed_pct: 50,
  zones: [
    { r: 225, g: 29, b: 72 },
    { r: 244, g: 63, b: 94 },
    { r: 14, g: 165, b: 233 },
    { r: 255, g: 255, b: 255 },
  ],
};

export const App: React.FC = () => {
  const [tab, setTab] = useState<TabId>("overview");
  const [reduceMotion, setReduceMotion] = useState<boolean>(false);
  const [connected, setConnected] = useState<boolean>(false);
  const [socketPath, setSocketPath] = useState<string>("/run/lomend.sock");
  const [rpcError, setRpcError] = useState<string | null>(null);
  const [startingMock, setStartingMock] = useState<boolean>(false);

  const [telemetry, setTelemetry] = useState<TelemetryFrame | null>(null);
  const [history, setHistory] = useState<TelemetryFrame[]>([]);
  const [capabilities, setCapabilities] = useState<CapabilityManifest | null>(null);
  const [doctor, setDoctor] = useState<DoctorReport | null>(null);
  const [profile, setProfile] = useState<PerformanceProfile>("balanced");
  const [fanConfig, setFanConfig] = useState<FanConfig>(DEFAULT_FAN);
  const [powerConfig, setPowerConfig] = useState<PowerConfig>(DEFAULT_POWER);
  const [gpuStatus, setGpuStatus] = useState<GpuStatus>(DEFAULT_GPU);
  const [lighting, setLighting] = useState<LightingConfig>(DEFAULT_LIGHTING);
  const [logs, setLogs] = useState<DaemonLogEntry[]>([]);

  const loadHistory = useCallback(async () => {
    try {
      const frames = await rpcCall<TelemetryFrame[]>("telemetry.get_history", {
        seconds: 300,
      });
      if (Array.isArray(frames) && frames.length > 0) {
        setHistory(frames.slice(-300));
      }
    } catch {
      // History endpoint may be empty on fresh daemon start.
    }
  }, []);

  const hydrateState = useCallback(async () => {
    const [connRes, sockRes] = await Promise.allSettled([
      getConnectionStatus(),
      getSocketPath(),
    ]);
    if (connRes.status === "fulfilled") {
      setConnected(connRes.value.connected);
      setSocketPath(connRes.value.socket);
    } else if (sockRes.status === "fulfilled") {
      setSocketPath(sockRes.value);
    }

    const results = await Promise.allSettled([
      rpcCall<CapabilityManifest>("system.get_capabilities"),
      rpcCall<DoctorReport>("system.doctor"),
      rpcCall<TelemetryFrame[]>("telemetry.get_history", { seconds: 300 }),
      rpcCall<DaemonLogEntry[]>("logs.recent", { limit: 100 }),
    ]);

    let anySuccess = false;
    if (results[0].status === "fulfilled") {
      setCapabilities(results[0].value);
      anySuccess = true;
    }
    if (results[1].status === "fulfilled") {
      setDoctor(results[1].value);
      anySuccess = true;
    }
    if (results[2].status === "fulfilled" && Array.isArray(results[2].value)) {
      if (results[2].value.length > 0) {
        setHistory(results[2].value.slice(-300));
      }
      anySuccess = true;
    }
    if (results[3].status === "fulfilled" && Array.isArray(results[3].value)) {
      setLogs(results[3].value);
      anySuccess = true;
    }

    if (anySuccess) {
      setConnected(true);
      setRpcError(null);
    }
  }, []);

  useEffect(() => {
    let cleanup: (() => void) | undefined;
    void hydrateState();
    void subscribeDaemonStream({
      onConnection: (info) => {
        setConnected(info.connected);
        setSocketPath(info.socket);
        if (info.connected) {
          setRpcError(null);
          void hydrateState();
        }
      },
      onTelemetry: (frame) => {
        setConnected(true);
        setTelemetry(frame);
        setProfile(frame.profile);
        setHistory((prev) => {
          const next = [...prev, frame];
          return next.length > 300 ? next.slice(next.length - 300) : next;
        });
      },
    }).then((fn) => {
      cleanup = fn;
    });

    return () => cleanup?.();
  }, [hydrateState]);

  const runRpc = async <T,>(fn: () => Promise<T>): Promise<T | null> => {
    try {
      setRpcError(null);
      return await fn();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setRpcError(msg);
      return null;
    }
  };

  const handleStartMockDaemon = async () => {
    setStartingMock(true);
    setRpcError(null);
    try {
      const sock = await startMockDaemon();
      setSocketPath(sock);
      setTimeout(() => {
        void hydrateState();
      }, 650);
    } catch (err) {
      setRpcError(err instanceof Error ? err.message : String(err));
    } finally {
      setStartingMock(false);
    }
  };

  const handleSelectProfile = async (next: PerformanceProfile) => {
    setProfile(next);
    await runRpc(() => rpcCall("control.set_profile", { profile: next }));
  };

  const handleSaveFan = async (cfg: FanConfig) => {
    const applied = await runRpc(() =>
      rpcCall<FanConfig>("control.set_fan_curve", { config: cfg })
    );
    if (applied) setFanConfig(applied);
  };

  const handleSetTdp = async (pl1: number, pl2: number) => {
    const applied = await runRpc(() =>
      rpcCall<PowerConfig>("control.set_cpu_tdp", {
        cpu_pl1_watts: pl1,
        cpu_pl2_watts: pl2,
      })
    );
    if (applied) setPowerConfig(applied);
  };

  const handleSetBattery = async (enabled: boolean, pct: number) => {
    const applied = await runRpc(() =>
      rpcCall<PowerConfig>("control.set_battery_limit", {
        enabled,
        limit_pct: pct,
      })
    );
    if (applied) setPowerConfig(applied);
  };

  const handleSetGpuMux = async (mode: GpuMuxMode) => {
    const status = await runRpc(() =>
      rpcCall<GpuStatus>("control.set_gpu_mux", { mode })
    );
    if (status) setGpuStatus(status);
  };

  const handleSaveLighting = async (cfg: LightingConfig) => {
    const applied = await runRpc(() =>
      rpcCall<LightingConfig>("control.set_rgb", { config: cfg })
    );
    if (applied) setLighting(applied);
  };

  const handleRegisterGame = async (rule: GameProfileRule) => {
    await runRpc(() => rpcCall("profile.register_game", { rule }));
  };

  // Dynamically derive visible tabs strictly from CapabilityManifest
  const navItems = useMemo(() => {
    const items: Array<{ id: TabId; label: string; icon: React.ReactNode }> = [
      { id: "overview", label: "Overview", icon: <LayoutDashboard size={16} /> },
    ];
    const hasFans =
      !capabilities ||
      capabilities.fan_rpm_read ||
      capabilities.fan_manual_control ||
      capabilities.fan_curve_control;
    if (hasFans) {
      items.push({ id: "fans", label: "Fan & Thermal Studio", icon: <Fan size={16} /> });
    }
    const hasPowerOrGpu =
      !capabilities ||
      capabilities.cpu_tdp_control ||
      capabilities.gpu_mux_modes.length > 0 ||
      capabilities.battery_charge_limit;
    if (hasPowerOrGpu) {
      items.push({ id: "power", label: "Power & GPU", icon: <Zap size={16} /> });
    }
    const hasLightingOrGames =
      !capabilities || capabilities.rgb_zones > 0 || capabilities.game_profiles;
    if (hasLightingOrGames) {
      items.push({
        id: "lighting",
        label: "RGB & Profiles",
        icon: <Keyboard size={16} />,
      });
    }
    items.push({ id: "diagnostics", label: "Diagnostics", icon: <Terminal size={16} /> });
    return items;
  }, [capabilities]);

  const titles: Record<TabId, string> = {
    overview: "System Overview",
    fans: "Fan & Thermal Studio",
    power: "Power Limits & Graphics MUX",
    lighting: "RGB Lighting & Game Profiles",
    diagnostics: "Hardware Diagnostics",
  };

  return (
    <div className={`app-shell ${reduceMotion ? "reduce-motion" : ""}`}>
      {/* Sidebar */}
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-diamond">
            <div className="brand-diamond-inner" />
          </div>
          <div>
            <div className="brand-title">Lomen</div>
            <div className="brand-sub">
              {capabilities?.os ? `${capabilities.os} · lomend IPC` : "lomend IPC"}
            </div>
          </div>
        </div>

        <nav className="nav-list">
          {navItems.map((item) => (
            <button
              key={item.id}
              type="button"
              className={`nav-item ${tab === item.id ? "active" : ""}`}
              onClick={() => setTab(item.id)}
            >
              {item.icon}
              <span>{item.label}</span>
            </button>
          ))}
        </nav>

        <div className="sidebar-footer">
          <div className="status-chip">
            <span>
              <span
                className={`status-dot ${
                  !connected ? "offline" : capabilities?.mock_mode ? "mock" : "online"
                }`}
              />
              {!connected
                ? "lomend offline"
                : capabilities?.mock_mode
                  ? "lomend (MOCK)"
                  : "lomend live"}
            </span>
            <Activity size={13} color="#64748b" />
          </div>

          <button
            type="button"
            className="btn"
            onClick={() => setReduceMotion((v) => !v)}
            style={{ width: "100%", justifyContent: "space-between", fontSize: 11.5 }}
          >
            <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <Sparkles size={13} /> Reduce Motion
            </span>
            <span className="mono" style={{ color: reduceMotion ? "#10b981" : "#64748b" }}>
              {reduceMotion ? "ON" : "OFF"}
            </span>
          </button>
        </div>
      </aside>

      {/* Main Panel */}
      <main className="main-area">
        <header className="topbar">
          <div className="topbar-title">{titles[tab]}</div>
          <div className="topbar-meta">
            {doctor && (
              <span className="badge mono">BOARD {doctor.board_name}</span>
            )}
            <span
              className={`badge ${
                !connected ? "danger" : capabilities?.mock_mode ? "warn" : "ok"
              }`}
            >
              {!connected
                ? "DAEMON DISCONNECTED"
                : capabilities?.mock_mode
                  ? "SIMULATED HARDWARE"
                  : "LIVE HARDWARE"}
            </span>
          </div>
        </header>

        <section className="content-scroll">
          {!connected && isTauriRuntime() && (
            <div
              className="watchdog-banner"
              style={{
                justifyContent: "space-between",
                background: "rgba(245, 158, 11, 0.12)",
                borderColor: "rgba(245, 158, 11, 0.45)",
                color: "#fde68a",
              }}
            >
              <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                <AlertTriangle size={18} />
                <div>
                  <strong>lomend daemon is not running</strong>{" "}
                  <span className="mono" style={{ fontSize: 11.5, opacity: 0.85 }}>
                    ({socketPath})
                  </span>
                  <div style={{ fontSize: 12, opacity: 0.85, marginTop: 2 }}>
                    Start the system daemon or launch local mock mode for testing.
                  </div>
                </div>
              </div>
              <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
                <button
                  type="button"
                  className="btn"
                  onClick={() => void hydrateState()}
                >
                  <RefreshCw size={13} /> Retry
                </button>
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={startingMock}
                  onClick={() => void handleStartMockDaemon()}
                >
                  <Play size={13} /> {startingMock ? "Starting..." : "Start Mock Daemon"}
                </button>
              </div>
            </div>
          )}

          {rpcError && (
            <div
              className="watchdog-banner"
              style={{ justifyContent: "space-between" }}
            >
              <span>
                <strong>IPC Error:</strong> {rpcError}
              </span>
              <button
                type="button"
                className="btn"
                onClick={() => setRpcError(null)}
                style={{ padding: "4px 10px", fontSize: 11 }}
              >
                Dismiss
              </button>
            </div>
          )}

          {tab === "overview" && (
            <OverviewView
              telemetry={telemetry}
              history={history}
              capabilities={capabilities}
              profile={profile}
              reduceMotion={reduceMotion}
              onSelectProfile={(p) => void handleSelectProfile(p)}
              onLoadHistory={loadHistory}
            />
          )}
          {tab === "fans" && (
            <FanStudioView
              fanConfig={fanConfig}
              telemetry={telemetry}
              capabilities={capabilities}
              onSaveFanConfig={handleSaveFan}
            />
          )}
          {tab === "power" && (
            <PowerGpuView
              power={powerConfig}
              gpu={gpuStatus}
              capabilities={capabilities}
              onSetTdp={handleSetTdp}
              onSetBatteryLimit={handleSetBattery}
              onSetGpuMux={handleSetGpuMux}
            />
          )}
          {tab === "lighting" && (
            <LightingView
              lighting={lighting}
              capabilities={capabilities}
              onSaveLighting={handleSaveLighting}
              onRegisterGame={handleRegisterGame}
            />
          )}
          {tab === "diagnostics" && (
            <DiagnosticsView
              doctor={doctor}
              logs={logs}
              socketPath={socketPath}
              onRefresh={hydrateState}
            />
          )}
        </section>
      </main>
    </div>
  );
};
