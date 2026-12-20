import type {
  CapabilityManifest,
  DaemonLogEntry,
  DoctorReport,
  FanConfig,
  GpuMuxMode,
  GpuStatus,
  LightingConfig,
  OmenKeyAction,
  PerformanceProfile,
  PowerConfig,
  TelemetryFrame,
} from "../../../shared/ts/ipc";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export const isTauriRuntime = (): boolean =>
  typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);

/**
 * Invoke a JSON-RPC 2.0 method on `omend` through the Tauri Unix socket bridge.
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
  onOmenKey?: (payload: { action: OmenKeyAction; timestamp: string }) => void;
}

export async function subscribeDaemonStream(
  handlers: StreamHandlers
): Promise<() => void> {
  if (isTauriRuntime()) {
    const { listen } = await import("@tauri-apps/api/event");
    const unlistenTelemetry = await listen<TelemetryFrame>(
      "omend://telemetry",
      (ev) => handlers.onTelemetry(ev.payload)
    );
    const unlistenConn = await listen<{ connected: boolean; socket: string }>(
      "omend://connection",
      (ev) => handlers.onConnection(ev.payload)
    );
    const unlistenKey = await listen<{ action: OmenKeyAction; timestamp: string }>(
      "omend://omen-key",
      (ev) => handlers.onOmenKey?.(ev.payload)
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
    handlers.onTelemetry(sampleBrowserPreviewTelemetry());
  }, 600);
  handlers.onTelemetry(sampleBrowserPreviewTelemetry());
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
  name: "NVIDIA GeForce RTX 4070 Laptop GPU (Preview)",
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
let previewOmenKey: OmenKeyAction = "toggle_window";
let previewTick = 0;

function sampleBrowserPreviewTelemetry(): TelemetryFrame {
  previewTick += 1;
  const t = previewTick * 0.4;
  const mult = previewProfile === "eco" ? 0.6 : previewProfile === "performance" ? 1.15 : 0.85;
  const cpuLoad = Math.min(98, Math.max(8, 42 * mult + Math.sin(t) * 18));
  const gpuLoad = Math.min(98, Math.max(4, 38 * mult + Math.cos(t * 0.7) * 16));
  const cpuTemp = Math.round((46 + cpuLoad * 0.42) * 10) / 10;
  const gpuTemp = Math.round((42 + gpuLoad * 0.38) * 10) / 10;
  const duty = previewFan.mode === "max" ? 100 : Math.min(95, Math.max(25, Math.round(cpuTemp * 0.9)));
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
    gpu_vram_used_mb: Math.round(1800 + gpuLoad * 48),
    gpu_vram_total_mb: 8192,
    fan_cpu_rpm: duty * 56,
    fan_gpu_rpm: duty * 54,
    fan_cpu_duty_pct: duty,
    fan_gpu_duty_pct: duty,
    system_power_w: Math.round((36 + cpuLoad * 0.55 + gpuLoad * 1.05) * 10) / 10,
    battery_pct: previewPower.battery_charge_limit_enabled ? previewPower.battery_charge_limit_pct : 98,
    ac_connected: true,
    profile: previewProfile,
    fan_mode: previewFan.mode,
    watchdog: "healthy",
  };
}

function browserFallbackRpc<T>(method: string, params: Record<string, unknown>): T {
  const caps: CapabilityManifest = {
    mock_mode: true,
    platform_profile: true,
    fan_rpm_read: true,
    fan_manual_control: true,
    fan_curve_control: true,
    cpu_tdp_control: true,
    gpu_telemetry: true,
    gpu_mux_switch: true,
    battery_charge_limit: true,
    keyboard_rgb: true,
    keyboard_rgb_zones: 4,
    omen_key_listener: true,
  };
  switch (method) {
    case "system.capabilities":
      return caps as T;
    case "system.doctor":
      return {
        daemon_version: "0.1.0",
        protocol_version: "1.0.0",
        mock_mode: true,
        board_vendor: "HP",
        board_name: "8C78",
        product_name: "OMEN Transcend 16 (Browser Preview)",
        kernel_version: "6.12.10-arch1-1",
        hp_wmi_loaded: true,
        power_profiles_daemon_active: false,
        platform_profile_path: "/sys/firmware/acpi/platform_profile",
        available_platform_profiles: ["low-power", "balanced", "performance"],
        hwmon_nodes: [
          { path: "/sys/class/hwmon/hwmon3", name: "hp", sensors: ["fan1_input", "fan2_input", "pwm1", "pwm1_enable"] },
          { path: "/sys/class/hwmon/hwmon4", name: "coretemp", sensors: ["temp1_input", "temp2_input"] },
        ],
        rapl_path: "/sys/class/powercap/intel-rapl:0",
        gpu_backend: "nvidia-smi + supergfxctl",
        rgb_backend: "hp-wmi 4-zone RGB",
        omen_key_device: "/dev/input/event14 (HP WMI hotkeys)",
        capabilities: caps,
        warnings: ["Running in Browser Preview fallback. Launch via `npm run tauri dev` to connect to `omend` Unix socket."],
      } as DoctorReport as T;
    case "profile.get":
      return { profile: previewProfile } as T;
    case "profile.set":
      previewProfile = params.profile as PerformanceProfile;
      return { profile: previewProfile } as T;
    case "fan.get_config":
      return previewFan as T;
    case "fan.set_config":
      previewFan = params.config as FanConfig;
      return previewFan as T;
    case "power.get_config":
      return previewPower as T;
    case "power.set_tdp":
      previewPower = {
        ...previewPower,
        cpu_pl1_watts: params.cpu_pl1_watts as number,
        cpu_pl2_watts: params.cpu_pl2_watts as number,
      };
      return previewPower as T;
    case "power.set_battery_limit":
      previewPower = {
        ...previewPower,
        battery_charge_limit_enabled: params.enabled as boolean,
        battery_charge_limit_pct: params.limit_pct as number,
      };
      return previewPower as T;
    case "gpu.get_status":
      return previewGpu as T;
    case "gpu.set_mux_mode": {
      const m = params.mode as GpuMuxMode;
      previewGpu = {
        ...previewGpu,
        pending_mode: m === previewGpu.current_mode ? null : m,
        reboot_required: m !== previewGpu.current_mode,
      };
      return previewGpu as T;
    }
    case "lighting.get_config":
      return previewLighting as T;
    case "lighting.set_config":
      previewLighting = params.config as LightingConfig;
      return previewLighting as T;
    case "omen_key.get_action":
      return { action: previewOmenKey } as T;
    case "omen_key.set_action":
      previewOmenKey = params.action as OmenKeyAction;
      return { action: previewOmenKey } as T;
    case "logs.recent":
      return [
        { timestamp: new Date().toISOString(), level: "INFO", target: "omend", message: "Preview mode active" },
      ] as DaemonLogEntry[] as T;
    default:
      return {} as T;
  }
}
