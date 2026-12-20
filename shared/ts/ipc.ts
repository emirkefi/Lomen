// Shared TypeScript IPC types mirroring `shared/omend-ipc` (JSON-RPC 2.0 over Unix socket)

export type PerformanceProfile = "eco" | "balanced" | "performance";

export type FanMode = "auto" | "max" | "manual" | "curve";

export interface FanCurvePoint {
  temp_c: number;
  duty_pct: number;
}

export interface FanCurve {
  points: FanCurvePoint[];
  hysteresis_c: number;
}

export interface FanConfig {
  mode: FanMode;
  manual_cpu_pct: number;
  manual_gpu_pct: number;
  cpu_curve: FanCurve;
  gpu_curve: FanCurve;
}

export interface PowerConfig {
  cpu_pl1_watts: number;
  cpu_pl2_watts: number;
  min_watts: number;
  max_watts: number;
  battery_charge_limit_enabled: boolean;
  battery_charge_limit_pct: number;
  backend: string;
}

export type GpuMuxMode = "hybrid" | "dedicated" | "integrated";

export interface GpuStatus {
  name: string;
  driver: string;
  current_mode: GpuMuxMode;
  pending_mode: GpuMuxMode | null;
  reboot_required: boolean;
  mux_backend: string;
  supported_modes: GpuMuxMode[];
}

export type RgbEffect = "static" | "breathing" | "wave" | "off";

export interface RgbColor {
  r: number;
  g: number;
  b: number;
}

export interface LightingConfig {
  enabled: boolean;
  effect: RgbEffect;
  brightness_pct: number;
  speed_pct: number;
  zones: [RgbColor, RgbColor, RgbColor, RgbColor];
}

export type OmenKeyAction =
  | "toggle_window"
  | "cycle_profile"
  | "toggle_max_fan"
  | "disabled";

export type WatchdogState =
  | "healthy"
  | { safety_override: { reason: string } };

export interface TelemetryFrame {
  timestamp: string;
  cpu_temp_c: number;
  cpu_load_pct: number;
  cpu_power_w: number;
  cpu_freq_mhz: number;
  gpu_temp_c: number;
  gpu_load_pct: number;
  gpu_power_w: number;
  gpu_clock_mhz: number;
  gpu_vram_used_mb: number;
  gpu_vram_total_mb: number;
  fan_cpu_rpm: number;
  fan_gpu_rpm: number;
  fan_cpu_duty_pct: number;
  fan_gpu_duty_pct: number;
  system_power_w: number;
  battery_pct: number;
  ac_connected: boolean;
  profile: PerformanceProfile;
  fan_mode: FanMode;
  watchdog: WatchdogState;
}

export interface CapabilityManifest {
  mock_mode: boolean;
  platform_profile: boolean;
  fan_rpm_read: boolean;
  fan_manual_control: boolean;
  fan_curve_control: boolean;
  cpu_tdp_control: boolean;
  gpu_telemetry: boolean;
  gpu_mux_switch: boolean;
  battery_charge_limit: boolean;
  keyboard_rgb: boolean;
  keyboard_rgb_zones: number;
  omen_key_listener: boolean;
}

export interface HwmonNodeInfo {
  path: string;
  name: string;
  sensors: string[];
}

export interface DoctorReport {
  daemon_version: string;
  protocol_version: string;
  mock_mode: boolean;
  board_vendor: string;
  board_name: string;
  product_name: string;
  kernel_version: string;
  hp_wmi_loaded: boolean;
  power_profiles_daemon_active: boolean;
  platform_profile_path: string | null;
  available_platform_profiles: string[];
  hwmon_nodes: HwmonNodeInfo[];
  rapl_path: string | null;
  gpu_backend: string;
  rgb_backend: string;
  omen_key_device: string | null;
  capabilities: CapabilityManifest;
  warnings: string[];
}

export interface DaemonLogEntry {
  timestamp: string;
  level: string;
  target: string;
  message: string;
}

export interface PingResponse {
  ok: boolean;
  daemon_version: string;
  protocol_version: string;
  uptime_secs: number;
  mock_mode: boolean;
}
