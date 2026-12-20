import type {
  BottleneckFlag,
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
} from "../../../shared/protocol/ts/protocol";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export const isTauriRuntime = (): boolean =>
  typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);

/**
 * Invoke a JSON-RPC 2.0 method on `lomend` through the Tauri IPC bridge.
 */
export async function rpcCall<T>(
  method: string,
  params: Record<string, unknown> = {}
): Promise<T> {
  if (isTauriRuntime()) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>("rpc_call", { method, params });
  }
  return browserFallbackRpc<T>(method, params);
}

export async function getSocketPath(): Promise<string> {
  if (isTauriRuntime()) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<string>("get_socket_path");
  }
  return "browser-preview://mock";
}

export async function getConnectionStatus(): Promise<{
  connected: boolean;
  socket: string;
}> {
  if (isTauriRuntime()) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<{ connected: boolean; socket: string }>(
      "get_connection_status"
    );
  }
  return { connected: true, socket: "browser-preview://mock" };
}

export async function startMockDaemon(): Promise<string> {
  if (isTauriRuntime()) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<string>("start_mock_daemon");
  }
  return "browser-preview://mock";
}

export interface StreamHandlers {
  onTelemetry: (frame: TelemetryFrame) => void;
  onConnection: (info: { connected: boolean; socket: string }) => void;
  onHotkey?: (payload: Record<string, unknown>) => void;
}

export async function subscribeDaemonStream(
  handlers: StreamHandlers
): Promise<() => void> {
  if (isTauriRuntime()) {
    const { listen } = await import("@tauri-apps/api/event");
    const unlistenTelemetry = await listen<TelemetryFrame>(
      "lomend://telemetry",
      (ev) => handlers.onTelemetry(ev.payload)
    );
    const unlistenConn = await listen<{ connected: boolean; socket: string }>(
      "lomend://connection",
      (ev) => handlers.onConnection(ev.payload)
    );
    const unlistenKey = await listen<Record<string, unknown>>(
      "lomend://hotkey",
      (ev) => handlers.onHotkey?.(ev.payload)
    );
    return () => {
      unlistenTelemetry();
      unlistenConn();
      unlistenKey();
    };
  }

  // Browser-only preview fallback (when opened via `vite` outside Tauri)
  handlers.onConnection({ connected: true, socket: "browser-preview://mock" });
  const timer = window.setInterval(() => {
    const frame = sampleBrowserPreviewTelemetry();
    previewHistory.push(frame);
    if (previewHistory.length > 300) {
      previewHistory.shift();
    }
    handlers.onTelemetry(frame);
  }, 600);
  const first = sampleBrowserPreviewTelemetry();
  previewHistory.push(first);
  handlers.onTelemetry(first);
  return () => window.clearInterval(timer);
}

// --- Lightweight Browser Preview Fallback (used ONLY outside Tauri) ---

let previewProfile: PerformanceProfile = "balanced";
let previewFan: FanConfig = {
  mode: "curve",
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
let previewPower: PowerConfig = {
  cpu_pl1_watts: 55,
  cpu_pl2_watts: 90,
  min_watts: 15,
  max_watts: 115,
  battery_charge_limit_enabled: true,
  battery_charge_limit_pct: 80,
  backend: "browser-preview",
};
let previewGpu: GpuStatus = {
  name: "Discrete Laptop GPU (Preview)",
  driver: "565.77",
  current_mode: "hybrid",
  pending_mode: null,
  reboot_required: false,
  mux_backend: "supergfxctl",
  supported_modes: ["hybrid", "dedicated", "integrated"],
};
let previewLighting: LightingConfig = {
  enabled: true,
  effect: "static",
  brightness_pct: 85,
  speed_pct: 50,
  zones: [
    { r: 225, g: 29, b: 72 },
    { r: 244, g: 63, b: 94 },
    { r: 14, g: 165, b: 233 },
    { r: 255, g: 255, b: 255 },
  ],
};
const previewGameRules: GameProfileRule[] = [];
const previewHistory: TelemetryFrame[] = [];
let previewTick = 0;

function sampleBrowserPreviewTelemetry(): TelemetryFrame {
  previewTick += 1;
  const t = previewTick * 0.4;
  const mult =
    previewProfile === "eco" ? 0.6 : previewProfile === "performance" ? 1.15 : 0.85;
  const cpuLoad = Math.min(98, Math.max(8, 42 * mult + Math.sin(t) * 18));
  const gpuLoad = Math.min(98, Math.max(4, 38 * mult + Math.cos(t * 0.7) * 16));
  const cpuTemp = Math.round((46 + cpuLoad * 0.42) * 10) / 10;
  const gpuTemp = Math.round((42 + gpuLoad * 0.38) * 10) / 10;
  const duty =
    previewFan.mode === "max"
      ? 100
      : Math.min(95, Math.max(25, Math.round(cpuTemp * 0.9)));
  const vramUsed = Math.round(1800 + gpuLoad * 48);
  const bottlenecks: BottleneckFlag[] = [];
  if (cpuTemp >= 85 || gpuTemp >= 82) bottlenecks.push("THERMAL_THROTTLE");
  if (vramUsed > 7400) bottlenecks.push("VRAM_LIMIT");

  return {
    timestamp: new Date().toISOString(),
    cpu_temp_c: cpuTemp,
    cpu_load_pct: Math.round(cpuLoad * 10) / 10,
    cpu_power_w: Math.round((12 + cpuLoad * 0.55) * 10) / 10,
    cpu_freq_mhz: Math.round(2800 + cpuLoad * 24),
    gpu_temp_c: gpuTemp,
    gpu_load_pct: Math.round(gpuLoad * 10) / 10,
    gpu_power_w: Math.round((10 + gpuLoad * 1.05) * 10) / 10,
    gpu_clock_mhz: Math.round(1200 + gpuLoad * 12),
    gpu_vram_used_mb: vramUsed,
    gpu_vram_total_mb: 8192,
    fan_cpu_rpm: duty * 56,
    fan_gpu_rpm: duty * 54,
    fan_cpu_duty_pct: duty,
    fan_gpu_duty_pct: duty,
    system_power_w: Math.round((36 + cpuLoad * 0.55 + gpuLoad * 1.05) * 10) / 10,
    battery_pct: previewPower.battery_charge_limit_enabled
      ? previewPower.battery_charge_limit_pct
      : 98,
    ac_connected: true,
    profile: previewProfile,
    fan_mode: previewFan.mode,
    bottlenecks,
    watchdog: "healthy",
  };
}

function browserFallbackRpc<T>(method: string, params: Record<string, unknown>): T {
  const caps: CapabilityManifest = {
    mock_mode: true,
    os: "linux",
    active_adapters: ["mock-thermal", "mock-power", "mock-gpu", "mock-rgb"],
    supported_profiles: ["eco", "balanced", "performance"],
    fan_rpm_read: true,
    fan_manual_control: true,
    fan_curve_control: true,
    cpu_tdp_control: true,
    cpu_tdp_min_w: 15,
    cpu_tdp_max_w: 115,
    gpu_telemetry: true,
    gpu_mux_modes: ["hybrid", "dedicated", "integrated"],
    battery_charge_limit: true,
    rgb_zones: 4,
    rgb_effects: ["static", "breathing", "wave", "off"],
    game_profiles: true,
  };
  switch (method) {
    case "system.get_capabilities":
      return caps as T;
    case "telemetry.get_history":
      return [...previewHistory] as T;
    case "system.doctor":
      return {
        daemon_version: "2.0.0",
        protocol_version: "2.0.0",
        os: "linux",
        kernel_or_build: "6.12.10-arch1-1",
        board_vendor: "Generic",
        board_name: "PREVIEW-BOARD",
        product_name: "Lomen Browser Preview",
        active_adapters: caps.active_adapters,
        capabilities: caps,
        warnings: [
          "Running in Browser Preview fallback. Launch via `npm run tauri dev` to connect to `lomend` IPC.",
        ],
      } as DoctorReport as T;
    case "control.set_profile":
      previewProfile = params.profile as PerformanceProfile;
      return { profile: previewProfile } as T;
    case "control.set_fan_curve":
      previewFan = (params.config as FanConfig) ?? previewFan;
      return previewFan as T;
    case "control.set_cpu_tdp":
      previewPower = {
        ...previewPower,
        cpu_pl1_watts: (params.cpu_pl1_watts as number) ?? previewPower.cpu_pl1_watts,
        cpu_pl2_watts: (params.cpu_pl2_watts as number) ?? previewPower.cpu_pl2_watts,
      };
      return previewPower as T;
    case "control.set_battery_limit":
      previewPower = {
        ...previewPower,
        battery_charge_limit_enabled: Boolean(params.enabled),
        battery_charge_limit_pct:
          (params.limit_pct as number) ?? previewPower.battery_charge_limit_pct,
      };
      return previewPower as T;
    case "control.set_gpu_mux": {
      const m = params.mode as GpuMuxMode;
      previewGpu = {
        ...previewGpu,
        pending_mode: m === previewGpu.current_mode ? null : m,
        reboot_required: m !== previewGpu.current_mode,
      };
      return previewGpu as T;
    }
    case "control.set_rgb":
      previewLighting = (params.config as LightingConfig) ?? previewLighting;
      return previewLighting as T;
    case "profile.register_game": {
      const rule = params.rule as GameProfileRule;
      const idx = previewGameRules.findIndex((r) => r.id === rule.id);
      if (idx >= 0) previewGameRules[idx] = rule;
      else previewGameRules.push(rule);
      return { registered: rule, total: previewGameRules.length } as T;
    }
    case "logs.recent":
      return [
        {
          timestamp: new Date().toISOString(),
          level: "INFO",
          target: "lomend",
          message: "Preview mode active",
        },
      ] as DaemonLogEntry[] as T;
    default:
      return {} as T;
  }
}
